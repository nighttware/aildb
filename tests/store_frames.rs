//! A file of version 2 that is put together with the codec and not by
//! a writer: what a reader gives of it and what `check` refuses.

use std::collections::BTreeMap;
use std::path::Path;

use aildb::format::attachment::{self, Attachment, Form};
use aildb::format::bytes::crc;
use aildb::format::frames::{Encoder, encode_table};
use aildb::format::root::Root;
use aildb::format::{BLOCK_HEADER_LEN, Header, Measure};
use aildb::store::Index;

const FRAME: u32 = 1 << 16;

fn text(len: usize) -> Vec<u8> {
    (0..)
        .flat_map(|i: u32| format!("line {i} of a text\n").into_bytes())
        .take(len)
        .collect()
}

fn frames_of(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = Encoder::new().unwrap();
    let (mut frames, mut ends) = (Vec::new(), Vec::new());
    for part in bytes.chunks(FRAME as usize) {
        frames.extend(encoder.encode(part).unwrap());
        ends.push(frames.len() as u64);
    }
    [encode_table(FRAME, &ends), frames].concat()
}

struct Made {
    bytes: Vec<u8>,
    all: BTreeMap<String, Attachment>,
}

impl Made {
    fn new() -> Made {
        let header = Header::new(3, Measure::Dot).unwrap().compressed();
        Made {
            bytes: header.encode().to_vec(),
            all: BTreeMap::new(),
        }
    }

    /// A block of `stored`, which is of an attachment of `bytes`.
    fn put(&mut self, name: &str, form: Form, stored: &[u8], bytes: &[u8]) {
        let a = Attachment {
            offset: self.bytes.len() as u64,
            stored: stored.len() as u64,
            stored_crc: crc(stored),
            form,
            len: bytes.len() as u64,
            crc: crc(bytes),
        };
        let header = attachment::block_header(stored.len() as u64);
        self.bytes.extend_from_slice(&header.encode());
        self.bytes.extend_from_slice(stored);
        self.bytes.resize(self.bytes.len().next_multiple_of(8), 0);
        self.all.insert(name.to_string(), a);
    }

    fn write(&self, path: &Path) {
        let mut root = Root {
            sequence: 1,
            ..Root::default()
        };
        root.sections.insert(
            attachment::SECTION.to_string(),
            attachment::encode(2, &self.all),
        );
        std::fs::write(path, [&self.bytes[..], &root.block()].concat()).unwrap();
    }
}

fn made() -> (Made, Vec<u8>) {
    let mut m = Made::new();
    let long = text(3 * FRAME as usize + 5);
    m.put("raw", Form::Raw, b"as it is", b"as it is");
    m.put("empty", Form::Raw, b"", b"");
    m.put("long", Form::Frames, &frames_of(&long), &long);
    let same = m.all["long"];
    m.all.insert("the same".into(), same);
    (m, long)
}

#[test]
fn what_a_reader_gives() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let (m, long) = made();
    m.write(&path);
    let index = Index::open(&path).unwrap();
    assert_eq!(index.header().version, 2);
    let report = index.verify().unwrap();
    assert_eq!((report.version, report.attachments), (2, 4));
    assert_eq!(report.attached, 8 + 2 * long.len() as u64);
    // the block of two names is counted once
    assert_eq!(report.stored, 8 + m.all["long"].stored);
    assert_eq!(report.detached, 0);
    let of = |name: &str| index.attachment(name).unwrap().unwrap();
    assert_eq!(of("raw").raw(), Some(&b"as it is"[..]));
    assert!(of("empty").is_empty());
    for name in ["long", "the same"] {
        assert_eq!(of(name).len(), long.len() as u64);
        // what is compressed is never given for the bytes
        assert_eq!(of(name).raw(), None);
        assert!(of(name).bytes().unwrap() == long);
    }
}

#[test]
fn what_check_refuses() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let why = |change: &dyn Fn(&mut Made)| {
        let (mut m, _) = made();
        change(&mut m);
        m.write(&path);
        Index::open(&path)
            .unwrap()
            .verify()
            .unwrap_err()
            .to_string()
    };
    let body = |m: &Made, name: &str| m.all[name].offset as usize + BLOCK_HEADER_LEN;

    // a byte of what is stored, and one after it
    let said = why(&|m| {
        let at = body(m, "long") + m.all["long"].stored as usize - 9;
        m.bytes[at] ^= 1;
    });
    assert!(said.contains("\"long\" has another CRC-32"), "{said}");
    let said = why(&|m| {
        let long = text(100_001);
        let mut stored = frames_of(&long);
        // so long that zeros are after it
        while stored.len() % 8 == 0 {
            let more = text(100_001 + stored.len());
            stored = frames_of(&more);
        }
        m.put("z", Form::Frames, &stored, &long);
        *m.bytes.last_mut().unwrap() = 1;
    });
    assert!(
        said.contains("\"z\" has bytes that are not zeros"),
        "{said}"
    );

    // what is stored is whole, and is of other bytes than the root says
    let said = why(&|m| {
        let (one, other) = (text(1000), vec![b'x'; 1000]);
        m.put("z", Form::Frames, &frames_of(&one), &other);
    });
    assert!(said.contains("\"z\" decodes to bytes of another"), "{said}");
    let said = why(&|m| {
        let one = text(1000);
        m.put("z", Form::Frames, &frames_of(&one), &one[..999]);
    });
    assert!(
        said.contains("\"z\": the frames of an attachment"),
        "{said}"
    );
    let said = why(&|m| m.put("z", Form::Frames, b"no frames at all", b"bytes"));
    assert!(
        said.contains("\"z\": the frames of an attachment"),
        "{said}"
    );

    // two names of one block that the root does not say alike
    for change in [
        (|a: &mut Attachment| a.len -= 1) as fn(&mut Attachment),
        |a| a.crc ^= 1,
        |a| a.stored_crc ^= 1,
        |a| a.stored -= 1,
    ] {
        let said = why(&|m| change(m.all.get_mut("the same").unwrap()));
        assert!(said.contains("is in the block of another"), "{said}");
    }
    // a length of what is stored that is not that of the block
    let said = why(&|m| m.all.get_mut("the same").unwrap().stored += 8);
    assert!(said.contains("where the file has none"), "{said}");
}
