//! A document of Word read for its headings, its paragraphs and its
//! tables, in their order, and cut into chunks (`docs/index.md`, "A
//! document of Word").

use std::collections::BTreeSet;
use std::io::{Cursor, Read};

use quick_xml::Reader;
use quick_xml::escape::resolve_predefined_entity;
use quick_xml::events::{BytesStart, Event};

use super::chunk::{Chunk, Limits, repeats, under};
use super::extract::Place;

/// A part of the body of a document, as it comes in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Block {
    /// A paragraph in the style of a heading, or with a level of the
    /// outline: its text.
    Heading(String),
    /// Any other paragraph that has text.
    Paragraph(String),
    /// A table: its rows, each the texts of its cells. The paragraphs
    /// of a cell are one text with a blank between two, and so is a
    /// table within a cell.
    Table(Vec<Vec<String>>),
}

/// The bytes of a part of a package that are read: no more than the
/// parts of a package may be together (`extract::MAX_EXPANDED`),
/// which is asked of a package before it is read here. A part has
/// no smaller limit of its own.
pub const MAX_PART: u64 = super::extract::MAX_EXPANDED;

/// The text of a part of the package, or nothing where the package
/// has no such part, or one that is not UTF-8 or too long.
fn part(archive: &mut zip::ZipArchive<Cursor<&[u8]>>, name: &str) -> Option<String> {
    let file = archive.by_name(name).ok()?;
    let mut text = String::new();
    file.take(MAX_PART + 1).read_to_string(&mut text).ok()?;
    (text.len() as u64 <= MAX_PART).then_some(text)
}

/// The value of the attribute of an element whose name ends with
/// `name` after its prefix, as `w:val`.
fn attribute(element: &BytesStart, name: &str) -> Option<String> {
    element
        .attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == name)
        .map(|a| a.value.into_owned())
}

/// What a reference of XML stands for: one of the five that XML
/// names, or a character by its number.
fn referred(name: &str) -> Option<String> {
    if let Some(number) = name.strip_prefix('#') {
        let code = match number.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => number.parse().ok()?,
        };
        return char::from_u32(code).map(String::from);
    }
    resolve_predefined_entity(name).map(str::to_string)
}

/// Whether the name of a style is that of a heading: `heading 1` to
/// `heading 9` or `Title`, the whole of it, in either case. A style
/// whose name begins so, as `Heading Notes` or the `heading 1 Char`
/// of the characters of a heading, is none.
fn heads(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    name == "title"
        || name
            .strip_prefix("heading ")
            .is_some_and(|level| matches!(level.as_bytes(), [b'1'..=b'9']))
}

/// The identifiers of the styles of a document that are headings:
/// those that `word/styles.xml` names `heading 1` to `heading 9` or
/// `Title`, whatever they are called in the language of the program
/// that wrote the document.
fn headings(styles: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut reader = Reader::from_str(styles);
    let mut style = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.local_name().as_ref() == "style" => {
                style = attribute(&e, "styleId");
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == "style" => style = None,
            Ok(Event::Start(e) | Event::Empty(e)) if e.local_name().as_ref() == "name" => {
                let named = attribute(&e, "val").unwrap_or_default();
                if heads(&named)
                    && let Some(id) = &style
                {
                    out.insert(id.clone());
                }
            }
            Ok(Event::Eof) | Err(_) => return out,
            Ok(_) => {}
        }
    }
}

/// A table that is being read.
#[derive(Default)]
struct Table {
    rows: Vec<Vec<String>>,
    row: Vec<String>,
    cell: String,
    /// Whether the row that is being read was deleted while the
    /// changes are kept: its properties say so.
    deleted: bool,
    /// Whether the cell that is being read was deleted so: its own
    /// properties say it, and not those of its row.
    gone: bool,
    /// Whether a cell of the row that is being read was deleted.
    less: bool,
    /// The paragraph that the table is within, as a table of a text
    /// box is: how many paragraphs were open where the table began,
    /// the text of the outermost so far, and whether it is a heading.
    /// The paragraphs of the table are counted from none, so that
    /// their text is that of their cells and of nothing else until
    /// the table ends.
    within: Option<(usize, String, bool)>,
}

/// A text added to another with a blank between the two.
fn join(to: &mut String, text: &str) {
    let text = text.trim();
    if text.is_empty() {
        return;
    }
    if !to.is_empty() {
        to.push(' ');
    }
    to.push_str(text);
}

/// The blocks of the body of a document, in their order, or nothing
/// for bytes that cannot be read as a document: no package, one
/// without `word/document.xml`, or one whose XML does not end: an
/// element is still open where it ends, also the document or its
/// body after a paragraph that is whole, or it has no body in a
/// document. A
/// paragraph without text is no block. What a paragraph has within
/// it, as the paragraphs of a text box, is of its text, with a blank
/// before it and after it; of a table within it, the cells that are
/// left when its rows and its cells that were deleted are taken out,
/// which is known where the table ends, and not before. What the
/// document keeps for a program that cannot draw something
/// (`Fallback`) and what was deleted are not read: a row of a table
/// that was deleted while the changes are kept
/// (`<w:trPr><w:del/></w:trPr>`) is no row of its table, though its
/// cells have their text as any other, and a cell that was deleted so
/// (`<w:tcPr><w:cellDel/></w:tcPr>`) is no cell of its row, nor is a
/// row of which every cell was. Neither are the properties
/// that something had before a change that is kept: a paragraph is
/// a heading by the style and the level it has now. The headers, the footers and
/// the notes are other parts of the package, and are not read.
pub fn blocks(bytes: &[u8]) -> Option<Vec<Block>> {
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let body = part(&mut archive, "word/document.xml")?;
    // the styles that are headings, or nothing for a package without
    // the part of the styles: only there is a style asked by its
    // identifier. A part that is there and names no heading, or
    // cannot be read, says that no style is one
    let styled = archive
        .index_for_name("word/styles.xml")
        .is_some()
        .then(|| {
            part(&mut archive, "word/styles.xml")
                .map(|s| headings(&s))
                .unwrap_or_default()
        });
    let mut out = Vec::new();
    let mut reader = Reader::from_str(&body);
    // the tables that are open, the innermost last
    let mut tables: Vec<Table> = Vec::new();
    // the paragraphs that are open, and the text and the kind of the
    // outermost
    let mut paragraphs = 0usize;
    let mut text = String::new();
    let mut heading = false;
    // whether the text of a run is being read, and how deep in what
    // is not read
    let mut run = false;
    let mut skipped = 0usize;
    // whether the properties of a row are being read
    let mut of_row = false;
    // and whether those of a cell are
    let mut of_cell = false;
    // the elements that are open, whether the outermost is a
    // document, and whether it has a body
    let mut open = 0usize;
    let mut rooted = false;
    let mut bodied = false;
    loop {
        let event = reader.read_event().ok()?;
        match &event {
            Event::Start(_) => open += 1,
            Event::End(_) => open = open.checked_sub(1)?,
            _ => {}
        }
        if skipped > 0 {
            match event {
                Event::Start(_) => skipped += 1,
                Event::End(_) => skipped -= 1,
                Event::Eof => return None,
                _ => {}
            }
            continue;
        }
        // an element that has nothing within it, as `<w:tab/>`
        let empty = matches!(event, Event::Empty(_));
        match event {
            Event::Start(e) | Event::Empty(e) => match e.local_name().as_ref() {
                "document" if !empty && open == 1 => rooted = true,
                // a body is within the document and nothing else,
                // and one of nothing is a body
                "body" if rooted && open == 1 + usize::from(!empty) => bodied = true,
                "Fallback" if !empty => skipped = 1,
                // the properties a paragraph, a row or anything
                // else had before a change that is kept
                // (`w:pPrChange`, `w:trPrChange`): what they say is
                // so no more, and a paragraph that was a heading
                // then is none
                former if !empty && former.ends_with("PrChange") => skipped = 1,
                "tbl" if !empty => {
                    // a table within a paragraph, as one of a text
                    // box: the paragraph waits as it is, and the
                    // table is read as one of the body is
                    let within = (paragraphs > 0).then(|| {
                        let outer = (paragraphs, std::mem::take(&mut text), heading);
                        paragraphs = 0;
                        outer
                    });
                    tables.push(Table {
                        within,
                        ..Table::default()
                    });
                }
                "tr" if !empty => {
                    if let Some(t) = tables.last_mut() {
                        t.row = Vec::new();
                        t.deleted = false;
                        t.less = false;
                    }
                }
                "trPr" => of_row = !empty,
                "del" if of_row => {
                    if let Some(t) = tables.last_mut() {
                        t.deleted = true;
                    }
                }
                // the runs that were deleted while the changes are
                // kept: their text is not that of a run
                // (`w:delText`), and what else they have, as a
                // hyphen, is deleted with it
                "del" if !empty => skipped = 1,
                "tcPr" => of_cell = !empty,
                "cellDel" if of_cell => {
                    if let Some(t) = tables.last_mut() {
                        t.gone = true;
                    }
                }
                "tc" => {
                    if let Some(t) = tables.last_mut() {
                        t.cell = String::new();
                        t.gone = false;
                        if empty {
                            // a cell of nothing is a cell of its row
                            t.row.push(String::new());
                        }
                    }
                }
                "p" if !empty => {
                    paragraphs += 1;
                    if paragraphs == 1 {
                        text.clear();
                        heading = false;
                    } else if !text.is_empty() && !text.ends_with(' ') {
                        text.push(' ');
                    }
                }
                "t" if !empty => run = paragraphs > 0,
                "pStyle" if paragraphs == 1 => {
                    let id = attribute(&e, "val").unwrap_or_default();
                    heading |= match &styled {
                        Some(styled) => styled.contains(&id),
                        None => {
                            let lower = id.to_lowercase();
                            lower.starts_with("heading") || lower == "title"
                        }
                    };
                }
                // a level of the outline below the ninth is that of
                // the text of the body
                "outlineLvl" if paragraphs == 1 => {
                    heading |= attribute(&e, "val")
                        .and_then(|v| v.parse::<u8>().ok())
                        .is_some_and(|level| level < 9);
                }
                "tab" | "br" | "cr"
                    if paragraphs > 0 && !text.is_empty() && !text.ends_with(' ') =>
                {
                    text.push(' ');
                }
                // a hyphen at which no line is broken is a hyphen of
                // its word; one at which a line may be broken
                // (`w:softHyphen`) is drawn only there, and is none
                "noBreakHyphen" if paragraphs > 0 => text.push('-'),
                _ => {}
            },
            Event::Text(t) if run => text.push_str(&t),
            Event::CData(t) if run => text.push_str(&t),
            Event::GeneralRef(r) if run => {
                // a reference that names nothing known is left out
                if let Some(said) = referred(&r) {
                    text.push_str(&said);
                }
            }
            Event::End(e) => match e.local_name().as_ref() {
                "t" => run = false,
                "p" if paragraphs > 0 => {
                    paragraphs -= 1;
                    if paragraphs > 0 {
                        // the words of a paragraph within another,
                        // as one of a text box, are apart from those
                        // that follow it as from those before it
                        if !text.is_empty() && !text.ends_with(' ') {
                            text.push(' ');
                        }
                        continue;
                    }
                    // a text of several lines is one line of a chunk
                    let said = text.split_whitespace().collect::<Vec<_>>().join(" ");
                    text.clear();
                    if said.is_empty() {
                        continue;
                    }
                    match (tables.last_mut(), heading) {
                        (Some(t), _) => join(&mut t.cell, &said),
                        (None, true) => out.push(Block::Heading(said)),
                        (None, false) => out.push(Block::Paragraph(said)),
                    }
                }
                "tc" => {
                    if let Some(t) = tables.last_mut() {
                        let cell = std::mem::take(&mut t.cell);
                        // a cell that was deleted is none of its
                        // row, with all that is in it: the cells
                        // after it are under the headings that are
                        // left
                        if std::mem::take(&mut t.gone) {
                            t.less = true;
                        } else {
                            t.row.push(cell);
                        }
                    }
                }
                "trPr" => of_row = false,
                "tcPr" => of_cell = false,
                "tr" => {
                    if let Some(t) = tables.last_mut() {
                        let row = std::mem::take(&mut t.row);
                        // a row that was deleted is none of the
                        // table: the first that is left is the
                        // headings of its columns; and so is a row
                        // of which every cell was deleted
                        let none = std::mem::take(&mut t.less) && row.is_empty();
                        if !std::mem::take(&mut t.deleted) && !none {
                            t.rows.push(row);
                        }
                    }
                }
                "tbl" => {
                    let Some(done) = tables.pop() else {
                        continue;
                    };
                    if let Some((open, before, was)) = done.within {
                        // the paragraph the table is within goes
                        // on: the cells that are left of the table
                        // are words of it, apart from one another
                        // and from those before and after them. A
                        // row and a cell that were deleted are not
                        // among them, since no text of the table
                        // came to the paragraph before here
                        paragraphs = open;
                        text = before;
                        heading = was;
                        for cell in done.rows.iter().flatten() {
                            join(&mut text, cell);
                        }
                        if !text.is_empty() {
                            text.push(' ');
                        }
                        continue;
                    }
                    match tables.last_mut() {
                        // a table within a cell is of the text of
                        // that cell
                        Some(outer) => {
                            for cell in done.rows.iter().flatten() {
                                join(&mut outer.cell, cell);
                            }
                        }
                        // a table without a text in a cell is no
                        // block
                        None if done.rows.iter().flatten().any(|c| !c.is_empty()) => {
                            out.push(Block::Table(done.rows));
                        }
                        None => {}
                    }
                }
                _ => {}
            },
            Event::Eof => break,
            _ => {}
        }
    }
    // a document whose XML ended with an element open, a paragraph,
    // a table, the body or the document itself, was not read to its
    // end: what it gave is a part of what the file had
    (open == 0 && bodied).then_some(out)
}

/// What is between two cells of a row in the text of a chunk, as in
/// that of a workbook.
const BETWEEN: &str = " | ";

/// What every chunk under a heading begins with: the heading, or
/// nothing for one that is too long to repeat (`chunk::repeats`).
/// `chunk::under` is given this and not the heading, so that the
/// bytes of a heading that is on no line are not counted where it
/// decides whether the headings of the columns of a table are
/// repeated.
fn begun(heading: &str, limits: Limits) -> &str {
    match repeats(heading, limits) {
        true => heading,
        false => "",
    }
}

/// The chunks of the blocks of a document, each with its place. The
/// blocks are numbered from 1 in their order, a heading, a paragraph
/// and a table each one, and `start` and `end` of a chunk are the
/// numbers of its first and its last block.
///
/// The paragraphs that follow one another under a heading are cut as
/// lines are (`chunk::under`): a line each, and every chunk begins
/// with the heading on a line of its own. The heading is in the
/// range of the first chunk under it, and is a chunk alone where
/// nothing is under it. A table is cut by itself: a row is a line
/// with ` | ` between its cells, and every chunk of the table begins
/// with the heading it is under and with its first row, the headings
/// of its columns.
///
/// A heading that is too long for every chunk to begin with
/// (`chunk::repeats`) is said once all the same: it is the first of
/// the paragraphs under it, a line as they are, and a chunk alone
/// before a table that follows it. The chunks of a table under it
/// begin with the headings of its columns alone, as those of a table
/// under no heading do, and the place of every chunk under it says
/// the whole heading still.
pub fn cut(blocks: &[Block], limits: Limits) -> (Vec<Chunk>, Vec<Place>) {
    let mut chunks = Vec::new();
    let mut places = Vec::new();
    // the heading that the blocks are under, and its number while
    // nothing under it was cut
    let mut heading = String::new();
    let mut pending: Option<u32> = None;
    // the paragraphs that follow one another, each with its number
    let mut lines: Vec<(u32, String)> = Vec::new();
    let mut tables = 0u64;
    // the paragraphs that are waiting, cut under their heading
    let flush = |lines: &mut Vec<(u32, String)>,
                 heading: &str,
                 pending: &mut Option<u32>,
                 chunks: &mut Vec<Chunk>,
                 places: &mut Vec<Place>| {
        // a heading that no chunk begins with is the first of the
        // lines under it, so that one chunk has its words
        if !lines.is_empty()
            && !heading.is_empty()
            && !repeats(heading, limits)
            && let Some(at) = *pending
        {
            lines.insert(0, (at, heading.to_string()));
        }
        for (text, of) in under(begun(heading, limits), lines, false, limits) {
            // the heading is in the range of the first chunk under it
            let first = pending.take().unwrap_or(of.0);
            chunks.push(Chunk {
                start: first as usize,
                end: of.1 as usize,
                text,
            });
            places.push(Place::Blocks {
                heading: heading.to_string(),
                table: None,
            });
        }
        lines.clear();
    };
    // a heading as chunks of itself, the block `at`
    let alone = |at: u32, heading: &str, chunks: &mut Vec<Chunk>, places: &mut Vec<Place>| {
        for (text, _) in under("", &[(at, heading.to_string())], false, limits) {
            chunks.push(Chunk {
                start: at as usize,
                end: at as usize,
                text,
            });
            places.push(Place::Blocks {
                heading: heading.to_string(),
                table: None,
            });
        }
    };
    for (i, block) in blocks.iter().enumerate() {
        let number = u32::try_from(i + 1).unwrap_or(u32::MAX);
        match block {
            Block::Heading(text) => {
                flush(&mut lines, &heading, &mut pending, &mut chunks, &mut places);
                if let Some(at) = pending.take() {
                    // nothing was under the heading before this one
                    alone(at, &heading, &mut chunks, &mut places);
                }
                heading = text.clone();
                pending = Some(number);
            }
            Block::Paragraph(text) => lines.push((number, text.clone())),
            Block::Table(rows) => {
                flush(&mut lines, &heading, &mut pending, &mut chunks, &mut places);
                tables += 1;
                let rows: Vec<(u32, String)> = rows
                    .iter()
                    .enumerate()
                    // a row of nothing is no line, and the rows keep
                    // their numbers
                    .filter(|(_, cells)| cells.iter().any(|c| !c.is_empty()))
                    .map(|(r, cells)| {
                        // the cells that are empty at the end of a
                        // row are not written
                        let last = cells
                            .iter()
                            .rposition(|c| !c.is_empty())
                            .map_or(0, |l| l + 1);
                        (
                            u32::try_from(r + 1).unwrap_or(u32::MAX),
                            cells[..last].join(BETWEEN),
                        )
                    })
                    .collect();
                // a heading that no chunk of the table begins with
                // is a chunk before them
                if !repeats(&heading, limits)
                    && let Some(at) = pending.take()
                {
                    alone(at, &heading, &mut chunks, &mut places);
                }
                let first = pending.take().unwrap_or(number);
                let begins = begun(&heading, limits);
                for (n, (text, of)) in under(begins, &rows, true, limits).into_iter().enumerate() {
                    chunks.push(Chunk {
                        start: if n == 0 { first } else { number } as usize,
                        end: number as usize,
                        text,
                    });
                    places.push(Place::Blocks {
                        heading: heading.clone(),
                        table: Some((tables, of.0, of.1)),
                    });
                }
            }
        }
    }
    flush(&mut lines, &heading, &mut pending, &mut chunks, &mut places);
    if let Some(at) = pending.take() {
        alone(at, &heading, &mut chunks, &mut places);
    }
    (chunks, places)
}
