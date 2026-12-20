//! Where a record of the index of a directory is in its file: what a
//! search gives back of a result beside its fields, the same from the
//! command, from the MCP server and to a program that shows the file.

use serde_json::{Map, Value as Json, json};

use crate::format::record::{RecordRef, ValueRef};

use super::extract::{self, FileExtractor};

/// The place of a record in its file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// Lines of a text, the first and the last, from 1.
    Lines { start: u64, end: u64 },
    /// A page of a PDF file, from 1.
    Page(u64),
    /// Rows of a sheet of a workbook: the range of the cells as Excel
    /// writes it, and its first and its last row.
    Cells {
        sheet: String,
        cells: String,
        rows: (u64, u64),
    },
    /// Blocks of a document of Word, the first and the last, from 1,
    /// the heading they are under, empty for none, and for rows of a
    /// table its number among the tables and its first and last row.
    Blocks {
        blocks: (u64, u64),
        heading: String,
        table: Option<(u64, u64, u64)>,
    },
    /// The whole of a picture, of this width and height in points.
    Picture { width: u64, height: u64 },
}

/// The file a record is of and its place in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// The path of the file from the directory.
    pub path: String,
    /// The format the file was read as: `text`, `pdf`, `xlsx`, `docx`,
    /// `png` or `jpeg`.
    pub format: &'static str,
    pub place: Place,
}

/// The source of a record that `aildb index` made; none for a record
/// that has not the fields of one, as a record of `aildb build`.
pub fn of(record: &RecordRef) -> Option<Source> {
    let text = |key: &str| match record.field(key) {
        Some(ValueRef::Text(t)) => Some(t),
        _ => None,
    };
    let number = |key: &str| match record.field(key) {
        Some(ValueRef::Integer(n)) => u64::try_from(n).ok(),
        _ => None,
    };
    let path = text("path")?.to_string();
    let language = text("language")?;
    let lines = || Some((number("start")?, number("end")?));
    let picture = [extract::Png.format(), extract::Jpeg.format()]
        .into_iter()
        .find(|f| *f == language);
    let (format, place) = if let Some(format) = picture {
        let place = Place::Picture {
            width: number("width")?,
            height: number("height")?,
        };
        (format, place)
    } else if language == extract::Xlsx.format() {
        let place = Place::Cells {
            sheet: text("sheet")?.to_string(),
            cells: text("cells")?.to_string(),
            rows: lines()?,
        };
        (extract::Xlsx.format(), place)
    } else if language == extract::Docx.format() {
        let table = match number("table") {
            Some(n) => Some((n, number("first_row")?, number("last_row")?)),
            None => None,
        };
        let place = Place::Blocks {
            blocks: lines()?,
            heading: text("heading").unwrap_or("").to_string(),
            table,
        };
        (extract::Docx.format(), place)
    } else if language == extract::Pdf.format() {
        // a text that has the name of a PDF file was said as `pdf`
        // before the reader of texts had the number 2. The record of
        // a page has the number of the page twice, so one of several
        // lines is of such a text; one of a single line cannot be
        // told from a page until a run has read the file again
        match lines()? {
            (page, end) if page == end => (extract::Pdf.format(), Place::Page(page)),
            (start, end) => (extract::Text.format(), Place::Lines { start, end }),
        }
    } else {
        let (start, end) = lines()?;
        (extract::Text.format(), Place::Lines { start, end })
    };
    Some(Source {
        path,
        format,
        place,
    })
}

impl Source {
    /// The source as an object of JSON: `path`, `format` and what the
    /// format has of a place.
    pub fn json(&self) -> Json {
        let mut v = Map::new();
        v.insert("path".into(), json!(self.path));
        v.insert("format".into(), json!(self.format));
        match &self.place {
            Place::Lines { start, end } => {
                v.insert("lines".into(), json!([start, end]));
            }
            Place::Page(page) => {
                v.insert("page".into(), json!(page));
            }
            Place::Cells { sheet, cells, rows } => {
                v.insert("sheet".into(), json!(sheet));
                v.insert("cells".into(), json!(cells));
                v.insert("rows".into(), json!([rows.0, rows.1]));
            }
            Place::Blocks {
                blocks,
                heading,
                table,
            } => {
                v.insert("blocks".into(), json!([blocks.0, blocks.1]));
                if !heading.is_empty() {
                    v.insert("heading".into(), json!(heading));
                }
                if let Some((number, first, last)) = table {
                    v.insert(
                        "table".into(),
                        json!({"number": number, "rows": [first, last]}),
                    );
                }
            }
            Place::Picture { width, height } => {
                v.insert("width".into(), json!(width));
                v.insert("height".into(), json!(height));
            }
        }
        Json::Object(v)
    }

    /// The source in words, a line for whoever reads a result.
    pub fn line(&self) -> String {
        let range = |what: &str, first: u64, last: u64| match first == last {
            true => format!("{what} {first}"),
            false => format!("{what}s {first} to {last}"),
        };
        let place = match &self.place {
            Place::Lines { start, end } => range("line", *start, *end),
            Place::Page(page) => format!("page {page}"),
            Place::Cells { sheet, cells, .. } => format!("sheet {sheet:?}, cells {cells}"),
            Place::Blocks {
                blocks,
                heading,
                table,
            } => {
                let mut said = match table {
                    Some((number, first, last)) => {
                        format!("{} of the table {number}", range("row", *first, *last))
                    }
                    None => range("block", blocks.0, blocks.1),
                };
                if !heading.is_empty() {
                    said.push_str(&format!(", under the heading {heading:?}"));
                }
                said
            }
            Place::Picture { width, height } => {
                format!("a picture of {width} by {height} points")
            }
        };
        format!("{} ({}): {place}", self.path, self.format)
    }
}
