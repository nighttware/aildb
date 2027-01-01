//! What the tests of files share: a file put together from
//! `docs/format.md` with the codec and no code of the store.
#![allow(dead_code)]

use std::path::{Path, PathBuf};

use aildb::format::bytes::put_f32s;
use aildb::format::record::{Record, Value, encode, encode_blobs};
use aildb::format::root::{Root, SegmentRef};
use aildb::format::segment::{PartKind, SegmentHead};
use aildb::format::{Header, Measure};

/// A segment block of `n` records of the dimension 2: the record `i`
/// of the segment has the name `<tag><i>`, the vector `(i, 1)`, the
/// field `n` equal to `i` and, with `data`, the data `data of <name>`.
pub fn segment(tag: &str, n: usize, data: bool) -> Vec<u8> {
    let mut vectors = Vec::new();
    let mut records = Vec::new();
    let mut texts = Vec::new();
    for i in 0..n {
        put_f32s(&mut vectors, &[i as f32, 1.0]);
        let name = format!("{tag}{i}");
        texts.push(format!("data of {name}"));
        records.push(Record::new(name).with("n", Value::Integer(i as i64)));
    }
    let records = encode(&records).unwrap();
    let blobs = encode_blobs(texts.iter().map(|t| t.as_bytes()));
    let mut parts: Vec<(PartKind, &[u8])> =
        vec![(PartKind::Vectors, &vectors), (PartKind::Records, &records)];
    if data {
        parts.push((PartKind::Data, &blobs));
    }
    SegmentHead::block(n as u64, &parts)
}

/// A file of the dimension 2 and the measure `l2` that is being put
/// together block by block.
pub struct Maker {
    pub bytes: Vec<u8>,
    pub segments: Vec<SegmentRef>,
    pub sequence: u64,
}

impl Maker {
    pub fn new() -> Maker {
        Maker {
            bytes: Header::new(2, Measure::L2).unwrap().encode().to_vec(),
            segments: Vec::new(),
            sequence: 0,
        }
    }

    /// A segment appended; the next root names it.
    pub fn segment(&mut self, tag: &str, n: usize, data: bool) -> &mut Maker {
        self.segments.push(SegmentRef {
            offset: self.bytes.len() as u64,
            records: n as u64,
            removed: Vec::new(),
        });
        self.bytes.extend_from_slice(&segment(tag, n, data));
        self
    }

    /// A root appended that names the segments so far.
    pub fn root(&mut self) -> &mut Maker {
        self.sequence += 1;
        let root = Root {
            sequence: self.sequence,
            segments: self.segments.clone(),
            sections: Default::default(),
        };
        self.bytes.extend_from_slice(&root.block());
        self
    }

    pub fn write(&self, dir: &Path, name: &str) -> PathBuf {
        write(dir, name, &self.bytes)
    }
}

pub fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

/// The names in `dir` of the files that a writer makes beside an
/// index while it writes, in their order.
pub fn temporary(dir: &Path) -> Vec<String> {
    let mut all: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.starts_with(".aildb-new."))
        .collect();
    all.sort();
    all
}

/// What a run of the executable printed and how it ended.
pub struct Ran {
    pub code: Option<i32>,
    pub out: String,
    pub err: String,
}

/// `aildb` started with `args` and, if there are any, the variables
/// `env` in its environment.
///
/// A run that ends with 5, another writer, is started again for two
/// seconds. A test that let go of a lock may find it held for an
/// instant more: another test of the same process that starts a child
/// at that moment has a copy of the open lock from its fork to its
/// exec. A command that ends with 5 has done nothing, so the last run
/// is the only one that counts, and a test that expects 5 gets it
/// after those two seconds.
pub fn aildb_env(args: &[&std::ffi::OsStr], env: &[(&str, &str)]) -> Ran {
    let started = std::time::Instant::now();
    loop {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_aildb"))
            .args(args)
            // what the machine of the test names is not the test's
            .env_remove("AILDB_DEVICE")
            .envs(env.iter().copied())
            .output()
            .unwrap();
        if o.status.code() == Some(5) && started.elapsed().as_secs() < 2 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            continue;
        }
        return Ran {
            code: o.status.code(),
            out: String::from_utf8(o.stdout).unwrap(),
            err: String::from_utf8(o.stderr).unwrap(),
        };
    }
}

pub fn aildb(args: &[&std::ffi::OsStr]) -> Ran {
    aildb_env(args, &[])
}

/// `aildb COMMAND FILE`.
pub fn on(command: &str, file: &Path) -> Ran {
    aildb(&[command.as_ref(), file.as_os_str()])
}

/// A PDF file whose pages have the given lines of text, in the font
/// Helvetica, with nothing compressed.
pub fn pdf_file(pages: &[&[&str]]) -> Vec<u8> {
    let mut objects: Vec<String> = Vec::new();
    let kids: Vec<String> = (0..pages.len())
        .map(|i| format!("{} 0 R", 4 + 2 * i))
        .collect();
    objects.push("<< /Type /Catalog /Pages 2 0 R >>".into());
    objects.push(format!(
        "<< /Type /Pages /Kids [{}] /Count {} >>",
        kids.join(" "),
        pages.len()
    ));
    objects.push(
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".into(),
    );
    for (i, lines) in pages.iter().enumerate() {
        objects.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>",
            5 + 2 * i
        ));
        let mut content = String::from("BT /F1 12 Tf 72 720 Td 14 TL\n");
        for line in lines.iter() {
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

/// A file of `pdf_file` with its page `number`, from 1, made one that
/// the reader cannot read: the page has no MediaBox, at which the
/// reader ends its thread. The bytes are as many, so that every
/// object is where the table says.
#[allow(dead_code)]
pub fn pdf_without_page(mut bytes: Vec<u8>, number: usize) -> Vec<u8> {
    let mark: &[u8] = b"/MediaBox [0 0 612 792]";
    let at = (0..bytes.len() - mark.len())
        .filter(|i| bytes[*i..].starts_with(mark))
        .nth(number - 1)
        .expect("the file has no such page");
    bytes[at..at + mark.len()].fill(b' ');
    bytes
}

/// A ZIP package of these parts, each a name and its bytes, as the
/// files of Word and of Excel are.
#[allow(dead_code)]
pub fn zip_file(parts: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in parts {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .expect("a part is started");
        zip.write_all(bytes).expect("a part is written");
    }
    zip.finish().expect("the package is ended").into_inner()
}

/// What a text is in XML.
#[allow(dead_code)]
pub fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The name of a column of a sheet, from 0: `A`, `Z`, `AA`. It is
/// computed here with no code of the engine.
#[allow(dead_code)]
pub fn column(mut n: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (n % 26) as u8) as char);
        if n < 26 {
            return out;
        }
        n = n / 26 - 1;
    }
}

/// A cell of a sheet of `xlsx_file`: its row, from 1, its column, from
/// 0, and what it says.
#[allow(dead_code)]
pub type SheetCell<'a> = (u32, usize, &'a str);

/// A workbook of Excel of these sheets, each a name and the cells
/// that have something, each with its row, from 1, its column, from
/// 0, and what it says: a cell that says a number is a number, and
/// any other is a text of its own. The file is the least that Excel
/// reads: the types, the relations, the workbook and a part for each
/// sheet.
#[allow(dead_code)]
pub fn xlsx_file(sheets: &[(&str, &[SheetCell])]) -> Vec<u8> {
    let mut types = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/xl/workbook.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet.main+xml"/>"#,
    );
    let mut book = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><workbook xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships"><sheets>"#,
    );
    let mut relations = String::from(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">"#,
    );
    let mut parts: Vec<(String, Vec<u8>)> = Vec::new();
    for (i, (name, cells)) in sheets.iter().enumerate() {
        let n = i + 1;
        types.push_str(&format!(
            r#"<Override PartName="/xl/worksheets/sheet{n}.xml" ContentType="application/vnd.openxmlformats-officedocument.spreadsheetml.worksheet+xml"/>"#
        ));
        book.push_str(&format!(
            r#"<sheet name="{}" sheetId="{n}" r:id="rId{n}"/>"#,
            xml(name)
        ));
        relations.push_str(&format!(
            r#"<Relationship Id="rId{n}" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/worksheet" Target="worksheets/sheet{n}.xml"/>"#
        ));
        let mut sheet = String::from(
            r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><worksheet xmlns="http://schemas.openxmlformats.org/spreadsheetml/2006/main"><sheetData>"#,
        );
        let mut rows: Vec<u32> = cells.iter().map(|c| c.0).collect();
        rows.sort_unstable();
        rows.dedup();
        for row in rows {
            sheet.push_str(&format!(r#"<row r="{row}">"#));
            let mut of_row: Vec<&SheetCell> = cells.iter().filter(|c| c.0 == row).collect();
            of_row.sort_by_key(|c| c.1);
            for (_, col, said) in of_row {
                let at = format!("{}{row}", column(*col));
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
        parts.push((format!("xl/worksheets/sheet{n}.xml"), sheet.into_bytes()));
    }
    types.push_str("</Types>");
    book.push_str("</sheets></workbook>");
    relations.push_str("</Relationships>");
    let top = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="xl/workbook.xml"/></Relationships>"#;
    let mut all: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", top.as_bytes()),
        ("xl/workbook.xml", book.as_bytes()),
        ("xl/_rels/workbook.xml.rels", relations.as_bytes()),
    ];
    for (name, bytes) in &parts {
        all.push((name, bytes));
    }
    zip_file(&all)
}

/// A paragraph of a document of Word, as the XML of its body.
#[allow(dead_code)]
pub fn docx_p(text: &str) -> String {
    format!(
        r#"<w:p><w:r><w:t xml:space="preserve">{}</w:t></w:r></w:p>"#,
        xml(text)
    )
}

/// A heading, in the style that `docx_file` names `heading 1` and
/// calls `Ttulo1`, as a Word in Portuguese does.
#[allow(dead_code)]
pub fn docx_h(text: &str) -> String {
    format!(
        r#"<w:p><w:pPr><w:pStyle w:val="Ttulo1"/></w:pPr><w:r><w:t>{}</w:t></w:r></w:p>"#,
        xml(text)
    )
}

/// A table of these rows of cells.
#[allow(dead_code)]
pub fn docx_table(rows: &[&[&str]]) -> String {
    let mut out = String::from("<w:tbl>");
    for row in rows {
        out.push_str("<w:tr>");
        for cell in *row {
            out.push_str(&format!("<w:tc>{}</w:tc>", docx_p(cell)));
        }
        out.push_str("</w:tr>");
    }
    out.push_str("</w:tbl>");
    out
}

/// A document of Word whose body is this XML: the least that Word
/// reads, the types, the relations, the styles and the document.
#[allow(dead_code)]
pub fn docx_file(body: &str) -> Vec<u8> {
    let types = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Default Extension="xml" ContentType="application/xml"/><Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/><Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/></Types>"#;
    let top = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"><Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/></Relationships>"#;
    let styles = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:styles xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/></w:style><w:style w:type="paragraph" w:styleId="Ttulo1"><w:name w:val="heading 1"/><w:basedOn w:val="Normal"/></w:style></w:styles>"#;
    let document = format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main" xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006"><w:body>{body}<w:sectPr/></w:body></w:document>"#
    );
    zip_file(&[
        ("[Content_Types].xml", types.as_bytes()),
        ("_rels/.rels", top.as_bytes()),
        ("word/styles.xml", styles.as_bytes()),
        ("word/document.xml", document.as_bytes()),
    ])
}

/// The beginning of a picture of PNG of this width and height: what
/// a PNG file begins with and its first chunk, `IHDR`, for colours
/// of three samples of 8 bits. The sum of the chunk is not computed
/// and no point follows: it is what is read for the size of a
/// picture.
#[allow(dead_code)]
pub fn png_head(width: u32, height: u32) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(b"IHDR");
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&height.to_be_bytes());
    // 8 bits, colours of three samples, and the three bytes after
    out.extend_from_slice(&[8, 2, 0, 0, 0]);
    out.extend_from_slice(&[0; 4]);
    out
}

/// The beginning of a picture of JPEG of this width and height: a
/// segment of the application, one of a comment, and a frame of the
/// kind `frame` (0xC0 is the usual one) with samples of `bits` bits.
#[allow(dead_code)]
pub fn jpeg_head(width: u16, height: u16, frame: u8, bits: u8) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    out.extend_from_slice(&[0xFF, 0xE0, 0, 16]);
    out.extend_from_slice(b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0");
    out.extend_from_slice(&[0xFF, 0xFE, 0, 6]);
    out.extend_from_slice(b"note");
    out.extend_from_slice(&[0xFF, frame, 0, 17, bits]);
    out.extend_from_slice(&height.to_be_bytes());
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&[3, 1, 0x22, 0, 2, 0x11, 1, 3, 0x11, 1]);
    out
}

/// The beginning of a picture of JPEG as `jpeg_head` gives it, with
/// the head of a scan of its three parts after the frame: what a
/// test puts after it is where the scan would be, which the engine
/// of the tests embeds the words of. Without the scan the bytes are
/// those of a file that ends before one, which is no picture
/// (`embed::check`).
#[allow(dead_code)]
pub fn jpeg_begun(width: u16, height: u16, frame: u8, bits: u8) -> Vec<u8> {
    let mut out = jpeg_head(width, height, frame, bits);
    out.extend_from_slice(&[0xFF, 0xDA, 0, 12, 3, 1, 0, 2, 0x11, 3, 0x11, 0, 63, 0]);
    out
}

/// The segments of a small picture of JPEG that a reader makes
/// points of: 64 by 48 points of one part, grey, in blocks of 8 by
/// 8 that are dark and light in turn. Each is whole, with its
/// marker and its length, and `jpeg_of` puts them in a file in the
/// order a test gives them.
#[allow(dead_code)]
pub struct JpegParts {
    /// What an application wrote: the segment of JFIF.
    pub application: Vec<u8>,
    /// One table of quantization of 64 numbers of a byte, a segment
    /// whose length is 67.
    pub quantization: Vec<u8>,
    /// Two tables of Huffman codes in one segment, of two codes and
    /// of one: its length is 39.
    pub huffman: Vec<u8>,
    /// The frame, of the usual kind.
    pub frame: Vec<u8>,
    /// The head of the one scan and the bytes of it.
    pub scan: Vec<u8>,
}

#[allow(dead_code)]
pub fn jpeg_parts() -> JpegParts {
    let segment = |marker: u8, body: &[u8]| {
        let mut out = vec![0xFF, marker];
        out.extend_from_slice(&(body.len() as u16 + 2).to_be_bytes());
        out.extend_from_slice(body);
        out
    };
    let mut quantization = vec![0u8];
    quantization.extend_from_slice(&[8; 64]);
    // the table 0 of the first numbers of a block: the code `0` for
    // no change and `10` for a change of 7 bits. And the table 0 of
    // the others: the code `0` for the end of the block
    let mut huffman = vec![0x00, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 7];
    huffman.extend_from_slice(&[0x10, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    // 8 bits, 48 lines of 64 points, one part: its name 1, one
    // sample for a point, the table of quantization 0
    let frame = [8, 0, 48, 0, 64, 1, 1, 0x11, 0];
    // the bits of the 48 blocks: the first number of a block is 0
    // or 100, which is the change from the block before, and no
    // other number follows it
    let mut bits: Vec<bool> = Vec::new();
    let mut before = 0i32;
    for block in 0..48 {
        let now = if (block / 8 + block % 8) % 2 == 0 {
            0
        } else {
            100
        };
        let change = now - before;
        before = now;
        if change == 0 {
            bits.push(false);
        } else {
            bits.extend_from_slice(&[true, false]);
            // a change below zero is written as one less, in 7 bits
            let written = if change < 0 { change + 127 } else { change };
            bits.extend((0..7).rev().map(|bit| written >> bit & 1 == 1));
        }
        bits.push(false);
    }
    while !bits.len().is_multiple_of(8) {
        bits.push(true);
    }
    let mut scan = segment(0xDA, &[1, 1, 0x00, 0, 63, 0]);
    for byte in bits.chunks(8) {
        let byte = byte.iter().fold(0u8, |all, bit| all << 1 | u8::from(*bit));
        scan.push(byte);
        // a byte of 0xFF in a scan is followed by one of zero
        if byte == 0xFF {
            scan.push(0);
        }
    }
    JpegParts {
        application: segment(0xE0, b"JFIF\0\x01\x01\0\0\x01\0\x01\0\0"),
        quantization: segment(0xDB, &quantization),
        huffman: segment(0xC4, &huffman),
        frame: segment(0xC0, &frame),
        scan,
    }
}

/// A file of JPEG of these segments, between the marker that begins
/// a picture and the one that ends it.
#[allow(dead_code)]
pub fn jpeg_of(segments: &[&[u8]]) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8];
    for segment in segments {
        out.extend_from_slice(segment);
    }
    out.extend_from_slice(&[0xFF, 0xD9]);
    out
}

/// The segment with the length it says made less by `less`, and
/// every byte of it as it was.
#[allow(dead_code)]
pub fn jpeg_shorter(segment: &[u8], less: u16) -> Vec<u8> {
    let mut out = segment.to_vec();
    let length = u16::from_be_bytes([out[2], out[3]]) - less;
    out[2..4].copy_from_slice(&length.to_be_bytes());
    out
}

/// A picture of PNG of this width and height whose points are what
/// `point` gives, red, green and blue, for the column and the row of
/// each. Its bytes are not packed to fewer, so no code packs them.
#[allow(dead_code)]
pub fn png_file(width: u32, height: u32, point: impl Fn(u32, u32) -> [u8; 3]) -> Vec<u8> {
    fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], body: &[u8]) {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        let mut summed = kind.to_vec();
        summed.extend_from_slice(body);
        out.extend_from_slice(&summed);
        out.extend_from_slice(&aildb::format::bytes::crc(&summed).to_be_bytes());
    }
    // the rows, each after a byte that says it is as it is
    let mut rows = Vec::new();
    for y in 0..height {
        rows.push(0);
        for x in 0..width {
            rows.extend_from_slice(&point(x, y));
        }
    }
    // a stream of zlib of blocks that are stored, and its Adler-32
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
    head.extend_from_slice(&width.to_be_bytes());
    head.extend_from_slice(&height.to_be_bytes());
    head.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &head);
    chunk(&mut out, b"IDAT", &packed);
    chunk(&mut out, b"IEND", &[]);
    out
}

/// A picture of PNG that is none: `png`, a file as `png_file` makes
/// it, whose packed points begin with a block of the kind 3, which
/// no stream of DEFLATE has. The byte after the two that begin the
/// stream of zlib says the kind of the first block, and the sum of
/// the chunk is computed again, so nothing but the stream is wrong.
#[allow(dead_code)]
pub fn png_of_no_block(png: &[u8]) -> Vec<u8> {
    let mut out = png.to_vec();
    // the head of 8 bytes, the chunk `IHDR` of 25, and the length
    // and the name of the chunk `IDAT`
    let at = 8 + 25;
    assert_eq!(&out[at + 4..at + 8], b"IDAT");
    let length = u32::from_be_bytes([out[at], out[at + 1], out[at + 2], out[at + 3]]) as usize;
    out[at + 8 + 2] |= 6;
    let sum = aildb::format::bytes::crc(&out[at + 4..at + 8 + length]);
    out[at + 8 + length..at + 12 + length].copy_from_slice(&sum.to_be_bytes());
    out
}
