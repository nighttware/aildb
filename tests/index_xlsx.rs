//! A workbook of Excel read for its rows and cut into chunks. The
//! file of the tests is written part by part by `common::xlsx_file`.

mod common;

use aildb::index::chunk::Limits;
use aildb::index::extract::{self, Place};
use aildb::index::xlsx::{self, Row, Sheet};
use common::xlsx_file;

fn row(number: u32, cells: &[(u32, &str)]) -> Row {
    Row {
        number,
        cells: cells.iter().map(|(c, t)| (*c, t.to_string())).collect(),
    }
}

fn cells(place: &Place) -> (&str, &str) {
    match place {
        Place::Cells { sheet, cells } => (sheet, cells),
        other => panic!("{other:?} is no place of a workbook"),
    }
}

/// A sheet of prices and one that begins away from the first cell.
fn workbook() -> Vec<u8> {
    xlsx_file(&[
        (
            "Prices",
            &[
                (1, 0, "Fruit"),
                (1, 1, "Price"),
                (1, 2, "Stock"),
                (2, 0, "Apple"),
                (2, 1, "1.5"),
                (2, 2, "40"),
                (3, 0, "Pear & quince"),
                (3, 2, "7"),
                (5, 0, "Plum"),
                (5, 1, "2"),
            ],
        ),
        ("Empty", &[]),
        (
            "Notes <2026>",
            &[
                (3, 2, "Who"),
                (3, 3, "What"),
                (4, 2, "Ana"),
                (4, 3, "two\nlines"),
            ],
        ),
    ])
}

#[test]
fn the_rows_of_the_sheets() {
    let sheets = xlsx::sheets(&workbook()).unwrap();
    assert_eq!(
        sheets,
        [
            Sheet {
                name: "Prices".to_string(),
                rows: vec![
                    row(1, &[(0, "Fruit"), (1, "Price"), (2, "Stock")]),
                    row(2, &[(0, "Apple"), (1, "1.5"), (2, "40")]),
                    row(3, &[(0, "Pear & quince"), (2, "7")]),
                    row(5, &[(0, "Plum"), (1, "2")]),
                ],
            },
            Sheet {
                name: "Empty".to_string(),
                rows: Vec::new(),
            },
            Sheet {
                name: "Notes <2026>".to_string(),
                rows: vec![
                    row(3, &[(2, "Who"), (3, "What")]),
                    row(4, &[(2, "Ana"), (3, "two\nlines")]),
                ],
            },
        ]
    );
    assert_eq!(sheets[0].columns(), Some((0, 2)));
    assert_eq!(sheets[1].columns(), None);
    assert_eq!(sheets[2].columns(), Some((2, 3)));
    // what is no workbook
    assert_eq!(xlsx::sheets(b"PK\x03\x04 nothing"), None);
    assert_eq!(xlsx::sheets(b""), None);
    let no_sheet = common::zip_file(&[("xl/workbook.xml", b"<workbook/>")]);
    assert!(xlsx::sheets(&no_sheet).is_none_or(|s| s.is_empty()));
}

#[test]
fn a_chunk_is_rows_under_the_headings_of_their_sheet() {
    let sheets = xlsx::sheets(&workbook()).unwrap();
    let (chunks, places) = xlsx::cut(&sheets, Limits::default());
    assert_eq!(chunks.len(), places.len());
    let said: Vec<(&str, &str, usize, usize, &str)> = chunks
        .iter()
        .zip(&places)
        .map(|(c, p)| (cells(p).0, cells(p).1, c.start, c.end, c.text.as_str()))
        .collect();
    assert_eq!(
        said,
        [
            (
                "Prices",
                "A1:C5",
                1,
                5,
                "Prices\nFruit | Price | Stock\nApple | 1.5 | 40\nPear & quince |  | 7\nPlum | 2\n"
            ),
            (
                "Notes <2026>",
                "C3:D4",
                3,
                4,
                "Notes <2026>\nWho | What\nAna | two lines\n"
            ),
        ]
    );
}

#[test]
fn the_headings_are_repeated_in_every_chunk_of_a_sheet() {
    let mut cells: Vec<(u32, usize, String)> = vec![(1, 0, "Item".into()), (1, 1, "Count".into())];
    for n in 2..=11u32 {
        cells.push((n, 0, format!("item number {n}")));
        cells.push((n, 1, n.to_string()));
    }
    let refs: Vec<(u32, usize, &str)> = cells.iter().map(|c| (c.0, c.1, c.2.as_str())).collect();
    let sheets = xlsx::sheets(&xlsx_file(&[("Stock", &refs)])).unwrap();
    // by the rows of a chunk: four of them, and the headings are none
    let limits = Limits {
        lines: 4,
        bytes: 1500,
    };
    let (chunks, places) = xlsx::cut(&sheets, limits);
    let ranges: Vec<&str> = places.iter().map(cells_of).collect();
    assert_eq!(ranges, ["A1:B5", "A6:B9", "A10:B11"]);
    assert!(
        chunks
            .iter()
            .all(|c| c.text.starts_with("Stock\nItem | Count\n"))
    );
    assert_eq!(
        chunks[1].text,
        "Stock\nItem | Count\nitem number 6 | 6\nitem number 7 | 7\nitem number 8 | 8\nitem number 9 | 9\n"
    );
    assert_eq!((chunks[2].start, chunks[2].end), (10, 11));
    // by the bytes of a chunk
    let limits = Limits {
        lines: 40,
        bytes: 80,
    };
    let (chunks, places) = xlsx::cut(&sheets, limits);
    assert!(chunks.len() > 3);
    assert!(chunks.iter().all(|c| c.text.len() <= 80), "{chunks:?}");
    assert!(
        chunks
            .iter()
            .all(|c| c.text.starts_with("Stock\nItem | Count\n"))
    );
    // every row is in one chunk, and the chunks follow one another
    assert_eq!(cells_of(&places[0]), format!("A1:B{}", chunks[0].end));
    for pair in chunks.windows(2) {
        assert_eq!(pair[0].end + 1, pair[1].start);
    }
    assert_eq!(chunks.last().unwrap().end, 11);
    let all: String = chunks.iter().map(|c| c.text.as_str()).collect();
    for n in 2..=11 {
        assert_eq!(all.matches(&format!("item number {n} | {n}\n")).count(), 1);
    }
}

fn cells_of(place: &Place) -> &str {
    cells(place).1
}

#[test]
fn a_row_of_more_bytes_than_a_chunk_is_cut() {
    let long = "é".repeat(200);
    let sheets = xlsx::sheets(&xlsx_file(&[(
        "S",
        &[(1, 0, "Text"), (2, 0, &long), (3, 0, "the end")],
    )]))
    .unwrap();
    let limits = Limits {
        lines: 40,
        bytes: 100,
    };
    let (chunks, places) = xlsx::cut(&sheets, limits);
    assert!(chunks.iter().all(|c| c.text.len() <= 100), "{chunks:?}");
    assert!(chunks.iter().all(|c| c.text.starts_with("S\nText\n")));
    // the pieces of the row are of that row, and give it back
    let of_row: Vec<usize> = (0..chunks.len())
        .filter(|i| (chunks[*i].start, chunks[*i].end) == (2, 2))
        .collect();
    assert!(of_row.len() > 4);
    assert!(of_row.iter().all(|i| cells_of(&places[*i]) == "A2:A2"));
    let again: String = of_row
        .iter()
        .map(|i| {
            chunks[*i]
                .text
                .strip_prefix("S\nText\n")
                .unwrap()
                .trim_end_matches('\n')
        })
        .collect();
    assert_eq!(again, long);
    assert_eq!(chunks.last().unwrap().text, "S\nText\nthe end\n");
    assert_eq!(cells_of(places.last().unwrap()), "A3:A3");

    // headings of more than half a chunk are a row as any other, and
    // a name of more is left out
    let wide = "a heading of many words ".repeat(4);
    let name = "a sheet of a long name, as 31 !";
    let sheets = xlsx::sheets(&xlsx_file(&[(name, &[(1, 0, &wide), (2, 0, "x")])])).unwrap();
    let (chunks, _) = xlsx::cut(&sheets, limits);
    assert!(chunks.iter().all(|c| c.text.len() <= 100), "{chunks:?}");
    assert!(chunks.iter().all(|c| c.text.starts_with(name)));
    assert_eq!(chunks.last().unwrap().text, format!("{name}\nx\n"));
    // a name of 31 characters, the most Excel allows, that are 62
    // bytes
    let name = "é".repeat(31);
    let sheets = xlsx::sheets(&xlsx_file(&[(&name, &[(1, 0, "h"), (2, 0, "x")])])).unwrap();
    let (chunks, places) = xlsx::cut(&sheets, limits);
    assert_eq!(chunks.len(), 1);
    assert_eq!(chunks[0].text, "h\nx\n");
    assert_eq!(cells(&places[0]), (name.as_str(), "A1:A2"));
}

#[test]
fn a_cell_far_from_the_one_before_it_is_named_by_its_column() {
    // a sheet of two cells, the second in the last column there is
    let sheets = xlsx::sheets(&xlsx_file(&[(
        "S",
        &[(1, 0, "Items"), (2, 16383, "Orange")],
    )]))
    .unwrap();
    let (chunks, places) = xlsx::cut(&sheets, Limits::default());
    let said: Vec<(&str, &str)> = chunks
        .iter()
        .zip(&places)
        .map(|(c, p)| (cells_of(p), c.text.as_str()))
        .collect();
    // the range is of the cells as they are in the sheet
    assert_eq!(said, [("A1:XFD2", "S\nItems\nXFD: Orange\n")]);
    // and by few bytes every chunk of the second row has its cell
    let limits = Limits {
        lines: 40,
        bytes: 16,
    };
    let (chunks, _) = xlsx::cut(&sheets, limits);
    let second: Vec<&str> = chunks
        .iter()
        .filter(|c| (c.start, c.end) == (2, 2))
        .map(|c| c.text.strip_prefix("S\nItems\n").unwrap())
        .collect();
    assert_eq!(second, ["XFD: Or\n", "ange\n"]);
    assert!(
        second.iter().all(|t| t.chars().any(char::is_alphanumeric)),
        "{second:?}"
    );

    // as many empty cells as are still written between two, and one
    // more; the cells after a far one follow it as any other
    let row = |cells: &[(u32, &str)]| xlsx::line(&row(1, cells), 0);
    assert_eq!(row(&[(0, "a"), (2, "c")]), "a |  | c");
    assert_eq!(row(&[(0, "a"), (9, "j")]), format!("a{}j", " | ".repeat(9)));
    assert_eq!(row(&[(0, "a"), (10, "k")]), "a | K: k");
    assert_eq!(
        row(&[(0, "a"), (100, "far"), (101, "next"), (103, "x")]),
        "a | CW: far | next |  | x"
    );
    assert_eq!(common::column(100), "CW");
    // the first cell of a row, near the first column of the sheet
    // and far from it
    assert_eq!(row(&[(8, "i")]), format!("{}i", " | ".repeat(8)));
    assert_eq!(row(&[(9, "j"), (10, "k")]), "J: j | k");
    assert_eq!(
        xlsx::line(&self::row(1, &[(12, "m")]), 4),
        format!("{}m", " | ".repeat(8))
    );
    assert_eq!(xlsx::line(&self::row(1, &[(13, "n")]), 4), "N: n");
}

#[test]
fn the_name_of_a_column_and_of_a_range() {
    for (n, name) in [
        (0, "A"),
        (25, "Z"),
        (26, "AA"),
        (27, "AB"),
        (701, "ZZ"),
        (702, "AAA"),
    ] {
        assert_eq!(xlsx::column_name(n), name);
        assert_eq!(common::column(n as usize), name);
    }
    assert_eq!(xlsx::column_name(16383), "XFD");
    assert_eq!(xlsx::range((0, 5), (2, 40)), "A2:F40");
}

#[test]
fn the_reader_of_a_workbook() {
    let bytes = workbook();
    let read = extract::extract("a/prices.xlsx", &bytes, Limits::default())
        .unwrap()
        .unwrap();
    assert_eq!(read.format, "xlsx");
    assert_eq!((read.chunks.len(), read.places.len()), (2, 2));
    assert!(read.unread.is_empty());
    // under the name of a document it is a workbook still
    let read = extract::extract("a/prices.docx", &bytes, Limits::default())
        .unwrap()
        .unwrap();
    assert_eq!(read.format, "xlsx");
    // a package that has the part of a workbook and cannot be read
    // as one gives nothing
    let none = common::zip_file(&[("xl/workbook.xml", b"<workbook><sheets><sheet")]);
    assert_eq!(
        extract::extract("a.xlsx", &none, Limits::default()),
        Err("it cannot be read as a workbook of Excel".to_string())
    );
}
