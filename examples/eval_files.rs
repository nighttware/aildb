//! The evaluation of a directory of several formats of
//! `docs/evaluation.md`: `make eval-files MODEL=FILE PROJECTOR=FILE`.
//!
//! `eval_files make SOURCES DIRECTORY` writes the files of the
//! directory from the sources of `example/eval-files/files`, which
//! are texts that a person reads and changes: `NAME.pdf.txt` is the
//! lines of the pages of `NAME.pdf`, a line `---` between two pages;
//! `NAME.xlsx.tsv` the rows of the sheets of `NAME.xlsx`, a line `#
//! SHEET` before those of each and a tab between two cells;
//! `NAME.docx.txt` the blocks of `NAME.docx`, a line each, `# ` before
//! a heading and `| ` before the cells of a row of a table;
//! `NAME.png.txt` a shape, its colour and that of what is behind it,
//! which `NAME.png` is drawn with; and any other file is copied.
//!
//! `eval_files run DIRECTORY QUERIES` asks the index of the directory,
//! which `aildb index` made, each query of `QUERIES`: a line of a
//! kind, the words, a path and a place, with tabs between them. The
//! place is `line=N`, `page=N`, `sheet=NAME,row=N`, `block=N`,
//! `table=N,row=N`, or `-` for the whole of a picture, and the place
//! of a query is the rank, among all records, of the first whose
//! source (`aildb::index::source`) is that path and has that place.
//! It is printed for each query, with the record that came first,
//! and for each kind how many are within 1 and 3 and the mean of
//! 1/place; then the time of an embedding and of a search at the
//! median, with the model loaded.

use std::io::Write;
use std::path::Path;
use std::process::ExitCode;

use aildb::embed::Options;
use aildb::error::{Error, Result};
use aildb::index::source::{self, Place, Source};
use aildb::index::{Texts, index_path};
use aildb::search::{MAX_LIMIT, Query, search};
use aildb::store::Index;

fn io(what: &str, path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    let said = format!("cannot {what} {}", path.display());
    move |e| Error::io(said, e)
}

/// A PDF file whose pages have these lines of text, in Helvetica.
fn pdf(pages: &[Vec<String>]) -> Vec<u8> {
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 4 + 2 * i))
        .collect();
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!(
            "<< /Type /Pages /Kids [{}] /Count {} >>",
            kids.join(" "),
            pages.len()
        ),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>"
            .to_string(),
    ];
    for (i, lines) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + 2 * i
        ));
        let mut content = String::from("BT /F1 12 Tf 72 720 Td 14 TL\n");
        for line in lines {
            let line = line
                .replace('\\', "\\\\")
                .replace('(', "\\(")
                .replace(')', "\\)");
            content.push_str(&format!("({line}) Tj T*\n"));
        }
        content.push_str("ET");
        objects.push(format!(
            "<< /Length {} >>\nstream\n{content}\nendstream",
            content.len()
        ));
    }
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{object}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn package(parts: &[(String, String)]) -> Result<Vec<u8>> {
    let bad = |e: zip::result::ZipError| Error::invalid(format!("a package is not written: {e}"));
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, text) in parts {
        zip.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
            .map_err(bad)?;
        zip.write_all(text.as_bytes())
            .map_err(|e| Error::io("cannot write a package", e))?;
    }
    Ok(zip.finish().map_err(bad)?.into_inner())
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn column(mut n: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            return out;
        }
        n = n / 26 - 1;
    }
}

const HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>"#;
const RELATIONS: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const OFFICE: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

fn top(target: &str) -> String {
    format!(
        r#"{HEAD}<Relationships xmlns="{RELATIONS}"><Relationship Id="rId1" Type="{OFFICE}/officeDocument" Target="{target}"/></Relationships>"#
    )
}

/// A workbook of these sheets, each a name and its rows of cells: a
/// cell that says a number is a number, and any other a text.
fn xlsx(sheets: &[(String, Vec<Vec<String>>)]) -> Result<Vec<u8>> {
    const MAIN: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";
    let mut types = format!(
        r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#
    );
    let mut book = format!(r#"{HEAD}<workbook xmlns="{MAIN}" xmlns:r="{OFFICE}"><sheets>"#);
    let mut relations = format!(r#"{HEAD}<Relationships xmlns="{RELATIONS}">"#);
    let mut parts = Vec::new();
    for (i, (name, rows)) in sheets.iter().enumerate() {
        let n = i + 1;
        types.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        ));
        book.push_str(&format!(
            r#"<sheet name="{}" sheetId="{n}" r:id="rId{n}"/>"#,
            xml(name)
        ));
        relations.push_str(&format!(
            r#"<Relationship Id="rId{n}" Type="{OFFICE}/worksheet" Target="worksheets/sheet{n}.xml"/>"#
        ));
        let mut sheet = format!(r#"{HEAD}<worksheet xmlns="{MAIN}"><sheetData>"#);
        for (r, cells) in rows.iter().enumerate() {
            let row = r + 1;
            sheet.push_str(&format!(r#"<row r="{row}">"#));
            for (c, said) in cells.iter().enumerate() {
                let at = format!("{}{row}", column(c));
                match said.parse::<f64>() {
                    Ok(_) => sheet.push_str(&format!(r#"<c r="{at}"><v>{said}</v></c>"#)),
                    Err(_) => sheet.push_str(&format!(
                        r#"<c r="{at}" t="inlineStr"><is><t xml:space="preserve">{}</t></is></c>"#,
                        xml(said)
                    )),
                }
            }
            sheet.push_str("</row>");
        }
        sheet.push_str("</sheetData></worksheet>");
        parts.push((format!("xl/worksheets/sheet{n}.xml"), sheet));
    }
    types.push_str("</Types>");
    book.push_str("</sheets></workbook>");
    relations.push_str("</Relationships>");
    let mut all = vec![
        ("[Content_Types].xml".to_string(), types),
        ("_rels/.rels".to_string(), top("xl/workbook.xml")),
        ("xl/workbook.xml".to_string(), book),
        ("xl/_rels/workbook.xml.rels".to_string(), relations),
    ];
    all.extend(parts);
    package(&all)
}

/// A document of Word of these lines: a heading after `# `, a row of
/// a table after `| `, its cells with ` | ` between them, and a
/// paragraph otherwise.
fn docx(lines: &[&str]) -> Result<Vec<u8>> {
    const MAIN: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
    let paragraph = |text: &str| {
        format!(
            r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
            xml(text)
        )
    };
    let mut body = String::new();
    let mut table = false;
    for line in lines {
        let row = line.strip_prefix("| ");
        if table && row.is_none() {
            body.push_str("</w:tbl>");
            table = false;
        }
        if let Some(cells) = row {
            if !table {
                body.push_str("<w:tbl>");
                table = true;
            }
            body.push_str("<w:tr>");
            for cell in cells.split(" | ") {
                body.push_str(&format!("<w:tc>{}</w:tc>", paragraph(cell.trim())));
            }
            body.push_str("</w:tr>");
        } else if let Some(heading) = line.strip_prefix("# ") {
            body.push_str(&format!(
                r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>{}</w:t></w:r></w:p>"#,
                xml(heading)
            ));
        } else {
            body.push_str(&paragraph(line));
        }
    }
    if table {
        body.push_str("</w:tbl>");
    }
    let types = format!(
        r#"{HEAD}<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#
    );
    let styles = format!(
        r#"{HEAD}<w:styles xmlns:w="{MAIN}"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Heading1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/></w:style></w:styles>"#
    );
    let document = format!(
        r#"{HEAD}<w:document xmlns:w="{MAIN}"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    package(&[
        ("[Content_Types].xml".to_string(), types),
        ("_rels/.rels".to_string(), top("word/document.xml")),
        ("word/styles.xml".to_string(), styles),
        ("word/document.xml".to_string(), document),
    ])
}

/// A picture of PNG, a square of `SIDE` points, whose points are
/// what `point` gives of the column and the row of each. Its bytes
/// are not packed to fewer.
fn png(point: impl Fn(i64, i64) -> [u8; 3]) -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut summed = kind.to_vec();
        summed.extend_from_slice(body);
        out.extend_from_slice(&summed);
        out.extend_from_slice(&aildb::format::bytes::crc(&summed).to_be_bytes());
    }
    let mut rows = Vec::new();
    for y in 0..SIDE {
        rows.push(0);
        for x in 0..SIDE {
            rows.extend_from_slice(&point(x, y));
        }
    }
    let mut packed = vec![0x78, 0x01];
    let mut pieces = rows.chunks(65535).peekable();
    while let Some(piece) = pieces.next() {
        packed.push(u8::from(pieces.peek().is_none()));
        packed.extend_from_slice(&(piece.len() as u16).to_le_bytes());
        packed.extend_from_slice(&(!(piece.len() as u16)).to_le_bytes());
        packed.extend_from_slice(piece);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &rows {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    packed.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut head = Vec::new();
    head.extend_from_slice(&(SIDE as u32).to_be_bytes());
    head.extend_from_slice(&(SIDE as u32).to_be_bytes());
    head.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &packed);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// The side of a picture, in points.
const SIDE: i64 = 448;

fn colour(name: &str) -> Option<[u8; 3]> {
    Some(match name {
        "red" => [220, 30, 30],
        "green" => [30, 160, 60],
        "blue" => [30, 60, 220],
        "yellow" => [250, 220, 30],
        "orange" => [245, 140, 20],
        "purple" => [130, 40, 170],
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        _ => return None,
    })
}

/// Whether the point is of the shape, in a square of `SIDE` points.
fn inside(shape: &str, x: i64, y: i64) -> Option<bool> {
    let (c, r) = (SIDE / 2, SIDE * 3 / 8);
    let (dx, dy) = (x - c, y - c);
    let far = dx * dx + dy * dy;
    Some(match shape {
        "circle" => far <= r * r,
        "ring" => far <= r * r && far >= (r * 2 / 3) * (r * 2 / 3),
        "square" => dx.abs() <= r && dy.abs() <= r,
        // its point is up: as wide at a row as the row is far from it
        "triangle" => dy >= -r && dy <= r && dx.abs() * 2 <= dy + r,
        "cross" => (dx.abs() <= r / 4 && dy.abs() <= r) || (dy.abs() <= r / 4 && dx.abs() <= r),
        "stripes" => (y / (SIDE / 8)) % 2 == 0,
        "checks" => (x / (SIDE / 8) + y / (SIDE / 8)) % 2 == 0,
        "star" => {
            // five points: the radius of the edge at each angle goes
            // from the outer one to the inner one and back
            let angle = (dx as f64).atan2(-(dy as f64));
            let fifth = std::f64::consts::TAU / 5.0;
            let within = (angle.rem_euclid(fifth) - fifth / 2.0).abs() / (fifth / 2.0);
            let edge = r as f64 * (0.42 + 0.58 * within);
            (far as f64).sqrt() <= edge
        }
        _ => return None,
    })
}

/// The file that the source `from` is made, and its name: the name
/// of the source without its last ending for one that is made, and
/// the bytes as they are for any other.
fn made(from: &Path) -> Result<(String, Vec<u8>)> {
    let name = from
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| Error::invalid(format!("{} has no name of UTF-8", from.display())))?;
    let bytes = std::fs::read(from).map_err(io("read", from))?;
    let said = || {
        String::from_utf8(bytes.clone())
            .map_err(|_| Error::invalid(format!("{} is no text of UTF-8", from.display())))
    };
    if let Some(to) = name.strip_suffix(".pdf.txt") {
        let text = said()?;
        let mut pages = vec![Vec::new()];
        for line in text.lines() {
            match (line == "---", pages.last_mut()) {
                (false, Some(page)) => page.push(line.to_string()),
                _ => pages.push(Vec::new()),
            }
        }
        return Ok((format!("{to}.pdf"), pdf(&pages)));
    }
    if let Some(to) = name.strip_suffix(".xlsx.tsv") {
        let text = said()?;
        let mut sheets: Vec<(String, Vec<Vec<String>>)> = Vec::new();
        for line in text.lines() {
            match (line.strip_prefix("# "), sheets.last_mut()) {
                (Some(sheet), _) => sheets.push((sheet.to_string(), Vec::new())),
                (None, Some((_, rows))) => {
                    rows.push(line.split('\t').map(str::to_string).collect())
                }
                (None, None) => {
                    return Err(Error::invalid(format!(
                        "{} has a row before the name of a sheet",
                        from.display()
                    )));
                }
            }
        }
        return Ok((format!("{to}.xlsx"), xlsx(&sheets)?));
    }
    if let Some(to) = name.strip_suffix(".docx.txt") {
        let text = said()?;
        let lines: Vec<&str> = text.lines().filter(|l| !l.is_empty()).collect();
        return Ok((format!("{to}.docx"), docx(&lines)?));
    }
    if let Some(to) = name.strip_suffix(".png.txt") {
        let text = said()?;
        let words: Vec<&str> = text.split_whitespace().collect();
        let drawn = match words[..] {
            [shape, front, back] => match (inside(shape, 0, 0), colour(front), colour(back)) {
                (Some(_), Some(front), Some(back)) => Some((shape, front, back)),
                _ => None,
            },
            _ => None,
        };
        let (shape, front, back) = drawn.ok_or_else(|| {
            Error::invalid(format!(
                "{} is not a shape, its colour and the colour behind it",
                from.display()
            ))
        })?;
        let picture = png(|x, y| match inside(shape, x, y) {
            Some(true) => front,
            _ => back,
        });
        return Ok((format!("{to}.png"), picture));
    }
    Ok((name.to_string(), bytes))
}

/// The files of `to` written from the sources of `from`, directory
/// by directory.
fn make(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to).map_err(io("make", to))?;
    let mut entries = Vec::new();
    for entry in std::fs::read_dir(from).map_err(io("list", from))? {
        entries.push(entry.map_err(io("list", from))?.path());
    }
    entries.sort();
    for entry in entries {
        if entry.is_dir() {
            let name = entry
                .file_name()
                .ok_or_else(|| Error::invalid("a directory has no name"))?;
            make(&entry, &to.join(name))?;
        } else {
            let (name, bytes) = made(&entry)?;
            let file = to.join(name);
            std::fs::write(&file, bytes).map_err(io("write", &file))?;
        }
    }
    Ok(())
}

/// Whether the source of a record has the place a query names.
fn at(source: &Source, place: &str) -> Result<bool> {
    let mut wanted = std::collections::BTreeMap::new();
    if place != "-" {
        for part in place.split(',') {
            let (key, value) = part
                .split_once('=')
                .ok_or_else(|| Error::invalid(format!("{place:?} is no place of a query")))?;
            wanted.insert(key, value);
        }
    }
    let number = |key: &str| -> Result<u64> {
        wanted
            .get(key)
            .and_then(|v| v.parse().ok())
            .ok_or_else(|| Error::invalid(format!("{place:?} has no number of {key}")))
    };
    let has =
        |keys: &[&str]| wanted.len() == keys.len() && keys.iter().all(|k| wanted.contains_key(k));
    Ok(match &source.place {
        Place::Lines { start, end } if has(&["line"]) => (*start..=*end).contains(&number("line")?),
        Place::Page(page) if has(&["page"]) => *page == number("page")?,
        Place::Cells { sheet, rows, .. } if has(&["sheet", "row"]) => {
            wanted.get("sheet") == Some(&sheet.as_str())
                && (rows.0..=rows.1).contains(&number("row")?)
        }
        Place::Blocks {
            blocks,
            table: None,
            ..
        } if has(&["block"]) => (blocks.0..=blocks.1).contains(&number("block")?),
        Place::Blocks {
            table: Some((n, first, last)),
            ..
        } if has(&["table", "row"]) => {
            *n == number("table")? && (*first..=*last).contains(&number("row")?)
        }
        Place::Picture { .. } => wanted.is_empty(),
        _ => false,
    })
}

fn median(times: &mut [f64]) -> f64 {
    times.sort_by(f64::total_cmp);
    times.get(times.len() / 2).copied().unwrap_or(f64::NAN)
}

fn run(dir: &Path, queries: &Path) -> Result<()> {
    let text = std::fs::read_to_string(queries).map_err(io("read", queries))?;
    // on the device that the command was given for the index, which
    // the script names in its report: the queries are timed on it
    let options = Options {
        device: std::env::var("AILDB_DEVICE").ok(),
        ..Options::default()
    };
    let mut texts = Texts::open(dir, &options)?;
    let index = Index::open(&index_path(dir))?;
    // the kind of each query and its place
    let mut places: Vec<(String, Option<usize>)> = Vec::new();
    let (mut embedding, mut searching) = (Vec::new(), Vec::new());
    for (n, line) in text.lines().enumerate() {
        let parts: Vec<&str> = line.split('\t').collect();
        let [kind, words, path, place] = parts[..] else {
            return Err(Error::invalid(format!(
                "line {} of the queries is not a kind, words, a path and a place",
                n + 1
            )));
        };
        let began = std::time::Instant::now();
        let vector = texts.query(words)?;
        embedding.push(began.elapsed().as_secs_f64() * 1000.0);
        let query = |limit| Query {
            vector: &vector,
            limit,
            filters: &[],
            threads: 0,
            integers: true,
            probes: None,
            recall: None,
        };
        let began = std::time::Instant::now();
        search(&index, &query(10))?;
        searching.push(began.elapsed().as_secs_f64() * 1000.0);
        let hits = search(&index, &query(MAX_LIMIT))?;
        let (mut found, mut first) = (None, String::new());
        for (rank, hit) in hits.iter().enumerate() {
            let s = &index.segments()[hit.segment];
            let record = index.records(s)?.get(hit.record as usize)?;
            if rank == 0 {
                first = format!("{} {:.3}", record.name, hit.score);
            }
            if let Some(source) = source::of(&record)
                && source.path == path
                && at(&source, place)?
            {
                found = Some(rank + 1);
                break;
            }
        }
        match found {
            Some(p) => println!("{p:>6}  {kind:<9}  {words}  [{first}]"),
            None => println!("  none  {kind:<9}  {words}  [{first}]"),
        }
        places.push((kind.to_string(), found));
    }
    println!();
    println!("records {}, queries {}", index.root().live(), places.len());
    let mut kinds: Vec<&str> = Vec::new();
    for (k, _) in &places {
        if !kinds.contains(&k.as_str()) {
            kinds.push(k);
        }
    }
    kinds.push("all");
    for kind in kinds {
        let of: Vec<Option<usize>> = places
            .iter()
            .filter(|(k, _)| kind == "all" || k == kind)
            .map(|(_, p)| *p)
            .collect();
        let within = |k: usize| of.iter().filter(|p| p.is_some_and(|p| p <= k)).count();
        let mrr: f64 =
            of.iter().flatten().map(|p| 1.0 / *p as f64).sum::<f64>() / of.len().max(1) as f64;
        println!(
            "{kind:<9}  {} queries, {} within 1, {} within 3, mean of 1/place {mrr:.3}",
            of.len(),
            within(1),
            within(3)
        );
    }
    println!(
        "a query embedded in {:.1} ms and searched in {:.3} ms at the median, the model loaded",
        median(&mut embedding),
        median(&mut searching)
    );
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let done = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["make", from, to] => make(Path::new(from), Path::new(to)),
        ["run", dir, queries] => run(Path::new(dir), Path::new(queries)),
        _ => {
            eprintln!(
                "usage: eval_files make SOURCES DIRECTORY | eval_files run DIRECTORY QUERIES"
            );
            return ExitCode::from(2);
        }
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("eval_files: {e}");
            ExitCode::from(e.status() as u8)
        }
    }
}
