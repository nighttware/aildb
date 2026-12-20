//! A workbook of Excel read for its cells and cut into chunks of rows
//! (`docs/index.md`, "A workbook of Excel").

use std::io::Cursor;

use calamine::{DataRef, Reader, SheetType, Xlsx};

use super::chunk::{Chunk, Limits, under};
use super::extract::Place;

/// A row of a sheet that has a cell with something in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Its number in the sheet, from 1, as Excel shows it.
    pub number: u32,
    /// Its cells that have something in them, each with its column,
    /// from 0, in the order of the columns.
    pub cells: Vec<(u32, String)>,
}

/// A sheet of a workbook: the rows that are not empty, in their order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Row>,
}

impl Sheet {
    /// The first and the last column that a row of the sheet has a
    /// cell in, from 0; nothing for a sheet without rows.
    pub fn columns(&self) -> Option<(u32, u32)> {
        let cells = || self.rows.iter().flat_map(|r| r.cells.iter().map(|c| c.0));
        Some((cells().min()?, cells().max()?))
    }
}

/// What a cell says, as a text: a number as Excel keeps it, a date as
/// `2026-12-15` and with its time, `2026-12-15 08:30:00`, where it
/// has one, and nothing for a cell that is empty.
fn said(value: &DataRef) -> String {
    match value {
        DataRef::Empty => String::new(),
        DataRef::String(s) => s.trim().to_string(),
        DataRef::SharedString(s) => s.trim().to_string(),
        DataRef::DateTime(d) if d.is_datetime() => {
            let (year, month, day, hour, minute, second, _) = d.to_ymd_hms_milli();
            let date = format!("{year:04}-{month:02}-{day:02}");
            match (hour, minute, second) {
                (0, 0, 0) => date,
                _ => format!("{date} {hour:02}:{minute:02}:{second:02}"),
            }
        }
        DataRef::DateTime(d) => d.as_f64().to_string(),
        DataRef::Int(n) => n.to_string(),
        DataRef::Float(n) => n.to_string(),
        DataRef::Bool(b) => b.to_string(),
        DataRef::DateTimeIso(t) | DataRef::DurationIso(t) => t.trim().to_string(),
        DataRef::Error(e) => e.to_string(),
    }
}

/// The sheets of a workbook with their rows, or nothing for bytes
/// that cannot be read as a workbook, one of which a sheet cannot be
/// read among them. The cells are read as they come in the file, and
/// no sheet is held as a rectangle of its cells: a sheet with a cell
/// far from the others is no more than its cells.
pub fn sheets(bytes: &[u8]) -> Option<Vec<Sheet>> {
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).ok()?;
    let names: Vec<String> = book
        .sheets_metadata()
        .iter()
        .filter(|s| s.typ == SheetType::WorkSheet)
        .map(|s| s.name.clone())
        .collect();
    let mut out = Vec::with_capacity(names.len());
    for name in names {
        let mut cells = book.worksheet_cells_reader(&name).ok()?;
        let mut rows: Vec<Row> = Vec::new();
        while let Some(cell) = cells.next_cell().ok()? {
            let text = said(cell.get_value());
            if text.is_empty() {
                continue;
            }
            let (row, column) = cell.get_position();
            let number = row.checked_add(1)?;
            match rows.last_mut() {
                Some(last) if last.number == number => last.cells.push((column, text)),
                _ => rows.push(Row {
                    number,
                    cells: vec![(column, text)],
                }),
            }
        }
        // a file may have its rows and its cells in another order
        // than that of the sheet
        rows.sort_by_key(|r| r.number);
        let mut joined: Vec<Row> = Vec::with_capacity(rows.len());
        for mut row in rows {
            match joined.last_mut() {
                Some(last) if last.number == row.number => last.cells.append(&mut row.cells),
                _ => joined.push(row),
            }
        }
        for row in &mut joined {
            row.cells.sort_by_key(|c| c.0);
        }
        out.push(Sheet { name, rows: joined });
    }
    Some(out)
}

/// What is between two cells of a row in the text of a chunk.
const BETWEEN: &str = " | ";

/// The most cells that are empty one after another in a row and
/// still written, each as nothing between two `BETWEEN`: a cell
/// after more of them is named by its column.
pub const GAP: u32 = 8;

/// A row as a line of text: its cells from the column `first` of the
/// sheet to the last it has, with nothing for one that is empty, so
/// that a cell is under the heading of its column. A cell that comes
/// after more than `GAP` empty ones, from the cell before it or from
/// the column `first`, is written with the letters of its column
/// before it, as `XFD: Orange`, and the empty ones are not written:
/// a row with a cell far away would be thousands of bytes of nothing,
/// which are cut into chunks that say nothing. The cells after such
/// a one follow it as they follow any other.
pub fn line(row: &Row, first: u32) -> String {
    let mut out = String::new();
    let mut next = first;
    let mut written = false;
    for (column, text) in &row.cells {
        // the empty cells before this one: the column of the cell
        // before it is none of them
        let empty = column.saturating_sub(next + u32::from(written));
        if empty > GAP {
            if written {
                out.push_str(BETWEEN);
            }
            out.push_str(&column_name(*column));
            out.push_str(": ");
            next = *column;
        }
        while next < *column {
            out.push_str(BETWEEN);
            next += 1;
        }
        written = true;
        // a cell of several lines is one line of the chunk
        for (i, part) in text
            .split(['\n', '\r'])
            .filter(|p| !p.is_empty())
            .enumerate()
        {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(part);
        }
    }
    out
}

/// The name of a column as Excel writes it: `A` for 0, `Z` for 25,
/// `AA` for 26.
pub fn column_name(mut column: u32) -> String {
    let mut letters = Vec::new();
    loop {
        letters.push(b'A' + (column % 26) as u8);
        if column < 26 {
            break;
        }
        column = column / 26 - 1;
    }
    letters.reverse();
    // the letters are of ASCII
    String::from_utf8(letters).unwrap_or_default()
}

/// The range of the cells of these columns, from 0, and these rows,
/// from 1, as Excel writes it: `A2:F40`.
pub fn range(columns: (u32, u32), rows: (u32, u32)) -> String {
    format!(
        "{}{}:{}{}",
        column_name(columns.0),
        rows.0,
        column_name(columns.1),
        rows.1
    )
}

/// The chunks of the sheets of a workbook, each with its place. A
/// chunk is rows of one sheet that follow one another, at most
/// `limits.lines` of them and `limits.bytes` bytes with what it
/// begins with: the name of the sheet on a line and, on the next,
/// the first row of the sheet, the headings of its columns, which
/// every chunk of the sheet repeats. The headings are left out where
/// the two lines would be more than half of the bytes of a chunk, and
/// the name too where it alone would be. A row of more bytes than a
/// chunk has left is cut into pieces at characters, each a chunk of
/// that one row. `start` and `end` of a chunk are the numbers of its
/// first and its last row.
pub fn cut(sheets: &[Sheet], limits: Limits) -> (Vec<Chunk>, Vec<Place>) {
    let mut chunks = Vec::new();
    let mut places = Vec::new();
    for sheet in sheets {
        let Some(columns) = sheet.columns() else {
            continue;
        };
        let lines: Vec<(u32, String)> = sheet
            .rows
            .iter()
            .map(|row| (row.number, line(row, columns.0)))
            .collect();
        for (text, rows) in under(&sheet.name, &lines, true, limits) {
            chunks.push(Chunk {
                start: rows.0 as usize,
                end: rows.1 as usize,
                text,
            });
            places.push(Place::Cells {
                sheet: sheet.name.clone(),
                cells: range(columns, rows),
            });
        }
    }
    (chunks, places)
}
