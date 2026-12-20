//! A file cut into the chunks of an index (`docs/index.md`, "How a
//! file is cut").

use std::collections::BTreeSet;

/// A file of more bytes than this is not read into memory: it is
/// read in parts and cut as they come (`stream`). A PDF file is read
/// whole whatever its length.
pub const MAX_FILE: u64 = 1 << 20;

/// What a PDF file was read up to in aildb 0.3.0. No run asks it any
/// more: a PDF file is read whatever its length. It is kept so that a
/// program that names it still compiles.
#[deprecated(note = "a PDF file is read whatever its length")]
pub const MAX_PDF: u64 = 64 << 20;

/// The limits of a chunk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    pub lines: usize,
    pub bytes: usize,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            lines: 40,
            bytes: 1500,
        }
    }
}

/// A chunk: its text and the first and the last of its lines, from 1.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chunk {
    pub start: usize,
    pub end: usize,
    pub text: String,
}

/// The text of a file, if it is one: UTF-8, with no byte below 0x20
/// but a tab, a line feed, a form feed and a carriage return, and no
/// 0x7F.
pub fn text(bytes: &[u8]) -> Option<&str> {
    match bytes.iter().all(|b| allowed(*b)) {
        true => std::str::from_utf8(bytes).ok(),
        false => None,
    }
}

/// Whether a text may have the byte.
fn allowed(b: u8) -> bool {
    b >= 0x20 && b != 0x7F || matches!(b, b'\t' | b'\n' | 0x0C | b'\r')
}

fn blank(line: &str) -> bool {
    line.trim().is_empty()
}

/// The least words of a chunk of a text that a blank line ends: one
/// of fewer goes on to the lines under it, so that the headings a
/// text begins with are no chunk of their own, which says nothing
/// and is near to much (`docs/index.md`, "How a file is cut").
pub const LEAST_WORDS: usize = 16;

/// The words of a text: what is between blanks and has a letter or
/// a digit, so the signs of a heading and a rule of dashes are none.
fn words(text: &str) -> usize {
    text.split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count()
}

/// A text cut line by line: `cut` for one that is given part by
/// part. A chunk goes to `out` when it is whole.
pub struct Cutter {
    limits: Limits,
    /// The least words of a chunk that a blank line ends.
    least: usize,
    /// The words of the lines of the chunk that is being made.
    words: usize,
    current: String,
    first: usize,
    count: usize,
    /// The lines that ended.
    number: usize,
}

impl Cutter {
    /// The cutter of a text, whose chunks have `LEAST_WORDS` words
    /// where a blank line ends them.
    pub fn new(limits: Limits) -> Cutter {
        Cutter::with_least(limits, LEAST_WORDS)
    }

    /// A cutter whose chunks have `least` words where a blank line
    /// ends them: 0 is the cut of the reader of texts before its
    /// number 3, and of the pages of a PDF file.
    pub fn with_least(limits: Limits, least: usize) -> Cutter {
        Cutter {
            limits,
            least,
            words: 0,
            current: String::new(),
            first: 0,
            count: 0,
            number: 0,
        }
    }

    fn push(&mut self, out: &mut Vec<Chunk>) {
        if self.count > 0 && !blank(&self.current) {
            out.push(Chunk {
                start: self.first,
                end: self.first + self.count - 1,
                text: std::mem::take(&mut self.current),
            });
        }
        self.current.clear();
        self.count = 0;
        self.words = 0;
    }

    /// The next line, with the line feed that ends it if it has one.
    pub fn line(&mut self, line: &str, out: &mut Vec<Chunk>) {
        if line.len() > self.limits.bytes {
            let mut rest = line;
            while !rest.is_empty() {
                let mut len = rest.len().min(self.limits.bytes);
                while !rest.is_char_boundary(len) {
                    len -= 1;
                }
                self.piece(&rest[..len], out);
                rest = &rest[len..];
            }
            self.end_line();
            return;
        }
        let limits = self.limits;
        if self.count > 0
            && (self.count == limits.lines || self.current.len() + line.len() > limits.bytes)
        {
            self.push(out);
        }
        self.number += 1;
        if self.count == 0 {
            self.first = self.number;
        }
        self.current.push_str(line);
        self.count += 1;
        // the words are counted only where they are asked for
        if self.least > 0 && self.words < self.least {
            self.words += words(line);
        }
        let half = self.count * 2 >= limits.lines || self.current.len() * 2 >= limits.bytes;
        if half && blank(line) && self.words >= self.least {
            self.push(out);
        }
    }

    /// A piece of the next line, which has more bytes than the limit:
    /// a chunk of that one line. `end_line` follows the last of them.
    pub fn piece(&mut self, piece: &str, out: &mut Vec<Chunk>) {
        self.push(out);
        if !blank(piece) {
            out.push(Chunk {
                start: self.number + 1,
                end: self.number + 1,
                text: piece.to_string(),
            });
        }
    }

    /// The line that was given in pieces ended.
    pub fn end_line(&mut self) {
        self.number += 1;
    }

    /// The text ended.
    pub fn finish(&mut self, out: &mut Vec<Chunk>) {
        self.push(out);
    }
}

/// The chunks of a text. A chunk is whole lines, as many as the limits
/// allow; once it has half of either limit it ends at a line that is
/// blank, so that a paragraph or a function is seldom cut, unless it
/// has fewer words than `LEAST_WORDS` by then. A line of more bytes
/// than the limit is cut into pieces, each a chunk of that one line.
/// A chunk of nothing but blank lines is not kept.
pub fn cut(text: &str, limits: Limits) -> Vec<Chunk> {
    cut_with(text, limits, LEAST_WORDS)
}

/// `cut` with another least number of words for a chunk that a blank
/// line ends (`Cutter::with_least`).
pub fn cut_with(text: &str, limits: Limits, least: usize) -> Vec<Chunk> {
    let mut out = Vec::new();
    let mut cutter = Cutter::with_least(limits, least);
    for line in text.split_inclusive('\n') {
        cutter.line(line, &mut out);
    }
    cutter.finish(&mut out);
    out
}

/// The longest beginning of `text` of at most `bytes` bytes that ends
/// at a character, and of one character at least.
fn beginning(text: &str, bytes: usize) -> &str {
    let mut end = bytes.min(text.len());
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    if end == 0 {
        end = text.chars().next().map_or(0, char::len_utf8);
    }
    &text[..end]
}

/// Whether every chunk of the lines under `name` begins with it
/// (`under`): a name that is with its line feed more than half of the
/// bytes of a chunk is on no line, and neither is one that is empty.
/// Who gives the lines says such a name in another way, if it is to
/// be said.
pub fn repeats(name: &str, limits: Limits) -> bool {
    !name.is_empty() && name.len() < limits.bytes / 2
}

/// Lines that follow one another cut into chunks under what they are
/// of: the rows of a sheet or of a table, the paragraphs of a
/// section. Each line has its number, and a chunk is given as its
/// text and the numbers of its first and its last line. A chunk has
/// at most `limits.lines` lines and `limits.bytes` bytes with what
/// every chunk begins with: `name` on a line, what the lines are of,
/// and with `headed` the first of the lines on the next, the
/// headings of the columns, which is then in the range of the first
/// chunk alone. The headings are a line as any other where the two
/// lines, with their line feeds, would be more than half of the bytes
/// of a chunk, and the name is left out where it alone would be: what
/// is half to the byte is repeated. A name that is empty is no line.
/// A line of more bytes than a chunk has left is cut into pieces at
/// characters, each a chunk of that one line. A line has no line feed
/// in it.
pub fn under(
    name: &str,
    lines: &[(u32, String)],
    headed: bool,
    limits: Limits,
) -> Vec<(String, (u32, u32))> {
    let mut out = Vec::new();
    let Some((first, headings)) = lines.first() else {
        return out;
    };
    let half = limits.bytes / 2;
    let named = match name.is_empty() {
        true => String::new(),
        false => format!("{name}\n"),
    };
    let (begins, headed) = if headed && named.len() + headings.len() < half {
        (format!("{named}{headings}\n"), true)
    } else if repeats(name, limits) {
        (named, false)
    } else {
        (String::new(), false)
    };
    let room = limits.bytes - begins.len();
    // the lines of the chunk that is being made, and its text after
    // what it begins with
    let mut of: Option<(u32, u32)> = None;
    let mut text = String::new();
    let mut count = 0;
    // the first line is in what the first chunk begins with, where
    // the headings are repeated
    if headed {
        of = Some((*first, *first));
    }
    for (number, said) in &lines[usize::from(headed)..] {
        if count == limits.lines || text.len() + said.len() + 1 > room {
            if let Some(of) = of.take() {
                out.push((format!("{begins}{text}"), of));
            }
            text.clear();
            count = 0;
        }
        if said.len() + 1 > room {
            // the line alone is more than a chunk: what was begun
            // with the headings alone is of the first line
            if let Some(of) = of.take() {
                out.push((format!("{begins}{text}"), of));
                text.clear();
                count = 0;
            }
            let mut rest = said.as_str();
            while !rest.is_empty() {
                let part = beginning(rest, room.saturating_sub(1).max(1));
                out.push((format!("{begins}{part}\n"), (*number, *number)));
                rest = &rest[part.len()..];
            }
            continue;
        }
        text.push_str(said);
        text.push('\n');
        count += 1;
        of = Some((of.map_or(*number, |r| r.0), *number));
    }
    if let Some(of) = of {
        out.push((format!("{begins}{text}"), of));
    }
    out
}

/// What `stream` read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Streamed {
    /// Whether what was read is a text, as `text` says it. If it is
    /// not, the reading ended at the part that showed it, and the sum
    /// is of nothing.
    pub text: bool,
    /// Whether the reading went to the end: `each` did not end it.
    pub whole: bool,
    pub bytes: u64,
    /// The SHA-256 of all the bytes, in hexadecimal digits.
    pub sha256: String,
    pub chunks: u64,
}

/// The bytes that are read of a file at a time.
const PART: usize = 1 << 16;

/// The chunks of a text of any length, which `cut` would give for the
/// whole of it, given to `each` one by one as `from` is read in parts:
/// no more of the text is held than a part and a chunk. `each` ends
/// the reading by returning `false`. `name` is what an error says
/// could not be read.
pub fn stream(
    from: impl std::io::Read,
    name: &std::path::Path,
    limits: Limits,
    each: &mut dyn FnMut(Chunk) -> crate::error::Result<bool>,
) -> crate::error::Result<Streamed> {
    stream_with(from, name, limits, LEAST_WORDS, each)
}

/// `stream` with another least number of words for a chunk that a
/// blank line ends: the chunks that `cut_with` would give.
pub fn stream_with(
    mut from: impl std::io::Read,
    name: &std::path::Path,
    limits: Limits,
    least: usize,
    each: &mut dyn FnMut(Chunk) -> crate::error::Result<bool>,
) -> crate::error::Result<Streamed> {
    use sha2::Digest;
    let mut sum = sha2::Sha256::new();
    let mut done = Streamed {
        text: true,
        whole: true,
        bytes: 0,
        sha256: String::new(),
        chunks: 0,
    };
    let mut cutter = Cutter::with_least(limits, least);
    let mut out = Vec::new();
    // the bytes of the line that has not ended, and whether pieces of
    // it were cut already
    let mut pending: Vec<u8> = Vec::new();
    let mut long = false;
    let mut part = vec![0; PART];
    let no_text = |mut done: Streamed| {
        done.text = false;
        done.sha256.clear();
        Ok(done)
    };
    loop {
        let n = match from.read(&mut part) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                return Err(crate::error::Error::io(
                    format!("cannot read {}", name.display()),
                    e,
                ));
            }
        };
        let ended = n == 0;
        // whether the bytes are UTF-8 is asked of each line and piece,
        // since a part may end within a character
        if part[..n].iter().any(|b| !allowed(*b)) {
            return no_text(done);
        }
        sum.update(&part[..n]);
        done.bytes += n as u64;
        pending.extend_from_slice(&part[..n]);
        let mut at = 0;
        loop {
            let rest = &pending[at..];
            let line = match rest.iter().position(|b| *b == b'\n') {
                Some(i) => Some(i + 1),
                None if ended && !rest.is_empty() => Some(rest.len()),
                None => None,
            };
            let Some(len) = line else {
                // what is left has no end of a line, which is looked
                // for once: the pieces of a line of more bytes than
                // the limit that are whole are cut of it
                let mut rest = rest;
                while rest.len() > limits.bytes {
                    let Some(piece) = first_piece(rest, limits.bytes) else {
                        return no_text(done);
                    };
                    cutter.piece(piece, &mut out);
                    long = true;
                    at += piece.len();
                    rest = &rest[piece.len()..];
                }
                if ended && long {
                    cutter.end_line();
                }
                break;
            };
            if long || len > limits.bytes {
                let mut rest = &rest[..len];
                while !rest.is_empty() {
                    let Some(piece) = first_piece(rest, limits.bytes) else {
                        return no_text(done);
                    };
                    cutter.piece(piece, &mut out);
                    rest = &rest[piece.len()..];
                }
                cutter.end_line();
                long = false;
            } else {
                let Ok(line) = std::str::from_utf8(&rest[..len]) else {
                    return no_text(done);
                };
                cutter.line(line, &mut out);
            }
            at += len;
        }
        pending.drain(..at);
        if ended {
            cutter.finish(&mut out);
        }
        for chunk in out.drain(..) {
            done.chunks += 1;
            if !each(chunk)? {
                done.whole = false;
                done.sha256.clear();
                return Ok(done);
            }
        }
        if ended {
            break;
        }
    }
    done.sha256 = sum.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(done)
}

/// The first piece of a line of more bytes than `most`: as many bytes
/// as `most` and no part of a character, or nothing if they are no
/// UTF-8.
fn first_piece(rest: &[u8], most: usize) -> Option<&str> {
    let mut len = rest.len().min(most);
    // a byte that goes on a character is not where a piece ends
    while len > 0 && len < rest.len() && rest[len] & 0xC0 == 0x80 {
        len -= 1;
    }
    match len {
        0 => None,
        _ => std::str::from_utf8(&rest[..len]).ok(),
    }
}

/// The bytes a PDF file begins with.
pub const PDF: &[u8] = b"%PDF-";

/// Whether the file begins as a PDF file does. One that cannot be
/// read does not: whoever reads it next finds why.
pub fn begins_pdf(file: &std::path::Path) -> bool {
    use std::io::Read;
    let mut first = [0; PDF.len()];
    std::fs::File::open(file)
        .and_then(|mut f| f.read_exact(&mut first))
        .is_ok_and(|()| first == PDF)
}

/// Whether the path names a PDF file, by its end.
pub fn names_pdf(path: &str) -> bool {
    path.len() >= 4 && path.as_bytes()[path.len() - 4..].eq_ignore_ascii_case(b".pdf")
}

/// What was read of a PDF file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Pdf {
    /// A chunk is the text of a page, and its two lines are the
    /// number of that page, from 1.
    pub chunks: Vec<Chunk>,
    /// The numbers of the pages that the reader could not read, in
    /// their order: the file has more than its chunks say. A page
    /// without text, as a page that is a picture is, is none of them.
    pub unread: Vec<u64>,
}

/// The chunks of a PDF file, or nothing for bytes that are no PDF
/// file or that cannot be read as one. A chunk is the text of a page,
/// and its two lines are the number of that page, from 1; a page of
/// more text than the limits allow is cut as a text is, into chunks of
/// that one page. A page without text, as a page that is a picture
/// is, gives no chunk, and so does a page that the reader cannot
/// read, whose number is kept: the file is read page by page, and
/// the others are kept.
pub fn pdf(bytes: &[u8], limits: Limits) -> Option<Pdf> {
    if !bytes.starts_with(PDF) {
        return None;
    }
    // the reader ends the thread for some files it cannot read: such
    // a file is one that cannot be read, and not the end of a run
    let doc = quietly(|| {
        let mut doc = pdf_extract::Document::load_mem(bytes).ok()?;
        if doc.is_encrypted() {
            // a file that is encrypted for no password is read
            doc.decrypt("").ok()?;
        }
        Some(doc)
    })??;
    let mut out = Pdf::default();
    let ids = quietly(|| doc.get_pages())?;
    for (number, id) in ids {
        // the reader calls itself for a form within a form and for a
        // page tree, with no end if one is within itself: the stack
        // of the thread would end, and the process with it
        if !quietly(|| ends(&doc, id)).unwrap_or(false) {
            out.unread.push(u64::from(number));
            continue;
        }
        let page = quietly(|| {
            let mut text = String::new();
            let mut to = pdf_extract::PlainTextOutput::new(&mut text);
            pdf_extract::output_doc_page(&doc, &mut to, number).ok()?;
            Some(text)
        });
        let Some(Some(page)) = page else {
            out.unread.push(u64::from(number));
            continue;
        };
        // what is no text in a string of a file is left out
        let clean: String = page
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect();
        // a page is cut as it was: the least words of a chunk are of
        // the reader of texts
        for piece in cut_with(&clean, limits, 0) {
            out.chunks.push(Chunk {
                start: number as usize,
                end: number as usize,
                text: piece.text,
            });
        }
    }
    Some(out)
}

/// How many forms may be one within another, and how many nodes of
/// the page tree above a page, in a page that is read.
const DEPTH: usize = 32;

/// What `object` is, if it names another object.
fn named<'a>(
    doc: &'a pdf_extract::Document,
    mut object: &'a pdf_extract::Object,
) -> Option<&'a pdf_extract::Object> {
    for _ in 0..DEPTH {
        match object.as_reference() {
            Ok(id) => object = doc.get_object(id).ok()?,
            Err(_) => return Some(object),
        }
    }
    None
}

/// Whether the reader comes to an end on the page `id`: the nodes
/// above it are not their own parents, and no form that its content
/// draws is drawn within itself, or deeper than `DEPTH`.
fn ends(doc: &pdf_extract::Document, id: pdf_extract::ObjectId) -> bool {
    let mut node = id;
    let mut resources = None;
    let mut above = 0;
    // of a node that is no dictionary the reader gives the page up by
    // itself
    while let Some(dict) = doc.get_object(node).ok().and_then(|o| o.as_dict().ok()) {
        if resources.is_none() {
            resources = dict
                .get(b"Resources")
                .ok()
                .and_then(|o| named(doc, o))
                .and_then(|o| o.as_dict().ok());
        }
        match dict.get(b"Parent").and_then(|p| p.as_reference()) {
            Ok(parent) => node = parent,
            Err(_) => break,
        }
        above += 1;
        if above > DEPTH {
            return false;
        }
    }
    // a page without resources draws no form that the reader finds
    let (Some(resources), Ok(content)) = (resources, doc.get_page_content(id)) else {
        return true;
    };
    drawn_end(
        doc,
        &content,
        resources,
        &mut Vec::new(),
        &mut BTreeSet::new(),
    )
}

/// A form as the reader draws it: its object, and the place in the
/// document of the resources it is drawn with, which are those of
/// what draws it if it has none of its own.
type Drawn = (pdf_extract::ObjectId, usize);

/// Whether the reader comes to an end on `content`, which is drawn
/// with `resources`: it draws what the operator `Do` names, as the
/// content of a form, and what that draws. `within` is the forms that
/// are being drawn, and `done` those that were found to end. A name
/// that the resources have and the content does not draw is not
/// looked at, as the reader does not look at it.
fn drawn_end<'a>(
    doc: &'a pdf_extract::Document,
    content: &[u8],
    resources: &'a pdf_extract::Dictionary,
    within: &mut Vec<Drawn>,
    done: &mut BTreeSet<Drawn>,
) -> bool {
    // on a content it cannot take apart, and on a name it does not
    // find, the reader ends by itself, under the guard of a page
    let Ok(content) = pdf_extract::content::Content::decode(content) else {
        return true;
    };
    let Some(objects) = resources
        .get(b"XObject")
        .ok()
        .and_then(|o| named(doc, o))
        .and_then(|o| o.as_dict().ok())
    else {
        return true;
    };
    for operation in &content.operations {
        if operation.operator != "Do" {
            continue;
        }
        let form = operation
            .operands
            .first()
            .and_then(|o| o.as_name().ok())
            .and_then(|name| objects.get(name).ok())
            .and_then(|o| o.as_reference().ok())
            .and_then(|id| Some((id, doc.get_object(id).ok()?.as_stream().ok()?)));
        let Some((id, form)) = form else {
            continue;
        };
        let its = form
            .dict
            .get(b"Resources")
            .ok()
            .and_then(|o| named(doc, o))
            .and_then(|o| o.as_dict().ok())
            .unwrap_or(resources);
        let key = (id, std::ptr::from_ref(its) as usize);
        if done.contains(&key) {
            continue;
        }
        // the same form with the same resources draws the same again
        if within.contains(&key) || within.len() >= DEPTH {
            return false;
        }
        // the bytes of the form as the reader takes them
        let bytes = match form.filters().is_ok() {
            true => form
                .decompressed_content()
                .unwrap_or_else(|_| form.content.clone()),
            false => form.content.clone(),
        };
        within.push(key);
        let ends = drawn_end(doc, &bytes, its, within, done);
        within.pop();
        if !ends {
            return false;
        }
        done.insert(key);
    }
    true
}

/// What `read` returns, or nothing if it ended its thread. While it
/// runs, a thread that ends so writes no line on the standard error:
/// a file that cannot be read is no failure of the program.
fn quietly<T>(read: impl FnOnce() -> T) -> Option<T> {
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    // what `read` borrows is only read by it, and what it was making
    // when it ended is dropped
    let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read));
    std::panic::set_hook(hook);
    done.ok()
}

/// The language that the end of a path names, `text` for one that
/// names none.
pub fn language(path: &str) -> &'static str {
    let name = path.rsplit('/').next().unwrap_or(path);
    let end = match name.rsplit_once('.') {
        Some((_, end)) => end.to_ascii_lowercase(),
        None => match name {
            "Makefile" | "makefile" | "GNUmakefile" => return "make",
            "Dockerfile" | "Containerfile" => return "dockerfile",
            _ => return "text",
        },
    };
    match end.as_str() {
        "aiw" => "ail",
        "rs" => "rust",
        "py" => "python",
        "js" | "mjs" | "cjs" | "jsx" => "javascript",
        "ts" | "tsx" => "typescript",
        "c" | "h" => "c",
        "cc" | "cpp" | "cxx" | "hpp" | "hh" => "cpp",
        "cs" => "csharp",
        "go" => "go",
        "java" => "java",
        "kt" | "kts" => "kotlin",
        "rb" => "ruby",
        "php" => "php",
        "swift" => "swift",
        "sh" | "bash" | "zsh" => "shell",
        "ps1" => "powershell",
        "sql" => "sql",
        "md" | "markdown" => "markdown",
        "html" | "htm" => "html",
        "css" | "scss" => "css",
        "json" => "json",
        "yaml" | "yml" => "yaml",
        "toml" => "toml",
        "xml" => "xml",
        "lua" => "lua",
        "zig" => "zig",
        "mk" => "make",
        "tex" => "tex",
        "pdf" => "pdf",
        "txt" => "text",
        _ => "text",
    }
}
