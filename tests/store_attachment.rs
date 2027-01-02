//! The attachments of an index on a disk: what a writer puts, takes
//! away and takes back, what a reader gives and `check` refuses, and
//! what a compaction keeps.

mod common;

use std::path::Path;

use aildb::format::attachment::{self, Attachment};
use aildb::format::bytes::{crc, put_f32s};
use aildb::format::record::Record;
use aildb::format::root::Root;
use aildb::format::segment::SegmentHead;
use aildb::format::{
    BLOCK_HEADER_LEN, BlockHeader, BlockKind, HEADER_LEN, Header, Measure, VERSION,
};
use aildb::store::{Index, NewSegment, Writer, compact};

fn header() -> Header {
    Header::new(3, Measure::Dot).unwrap()
}

fn add(w: &mut Writer, tag: &str, n: usize) {
    let mut vectors = Vec::new();
    let mut records = Vec::new();
    for i in 0..n {
        put_f32s(&mut vectors, &[i as f32, 1.0, -1.0]);
        records.push(Record::new(format!("{tag}{i}")));
    }
    w.add(&NewSegment {
        vectors: &[&vectors],
        records: &records,
        data: None,
        integers: false,
        groups: None,
    })
    .unwrap();
}

fn attach(w: &mut Writer, name: &str, bytes: &[u8]) {
    w.attach(name, bytes.len() as u64, &mut &bytes[..]).unwrap();
}

/// The attachments of an index that `check` accepts, each with its
/// bytes.
fn attached(path: &Path) -> Vec<(String, Vec<u8>)> {
    let index = Index::open(path).unwrap();
    index.verify().unwrap();
    index
        .attachments()
        .keys()
        .map(|name| {
            (
                name.clone(),
                index
                    .attachment(name)
                    .unwrap()
                    .unwrap()
                    .bytes()
                    .unwrap()
                    .to_vec(),
            )
        })
        .collect()
}

fn pair(name: &str, bytes: &[u8]) -> (String, Vec<u8>) {
    (name.to_string(), bytes.to_vec())
}

#[test]
fn attachments_are_of_the_index_when_they_are_published() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "a", 2);
    attach(&mut w, "one", b"the bytes of one");
    attach(&mut w, "none", b"");
    attach(&mut w, "docs/nine.bin", &[9u8; 9]);
    w.publish().unwrap();
    drop(w);
    assert_eq!(
        attached(&path),
        [
            pair("docs/nine.bin", &[9; 9]),
            pair("none", b""),
            pair("one", b"the bytes of one")
        ]
    );
    let index = Index::open(&path).unwrap();
    assert_eq!(index.attachment("two").unwrap(), None);
    let one = index.attachments()["one"];
    assert_eq!((one.len, one.crc), (16, crc(b"the bytes of one")));
    let report = index.verify().unwrap();
    assert_eq!(
        (report.attachments, report.attached, report.detached),
        (3, 25, 0)
    );
    drop(index);

    // what is put and not published is not of the index, and the
    // next writer takes its bytes away
    let before = std::fs::read(&path).unwrap();
    let mut w = Writer::append(&path).unwrap();
    attach(&mut w, "two", b"never published");
    assert!(w.detach("one"));
    drop(w);
    assert_eq!(attached(&path).len(), 3);
    drop(Writer::append(&path).unwrap());
    assert_eq!(std::fs::read(&path).unwrap(), before);

    // one in the place of another, one taken away, one more
    let mut w = Writer::append(&path).unwrap();
    attach(&mut w, "one", b"other bytes");
    assert!(w.detach("none"));
    assert!(!w.detach("none"));
    assert!(!w.detach("never"));
    attach(&mut w, "two", b"2");
    w.publish().unwrap();
    drop(w);
    assert_eq!(
        attached(&path),
        [
            pair("docs/nine.bin", &[9; 9]),
            pair("one", b"other bytes"),
            pair("two", b"2")
        ]
    );
    // the file was appended to, and has the bytes of before
    let after = std::fs::read(&path).unwrap();
    assert_eq!(&after[..before.len()], &before[..]);
    let report = Index::open(&path).unwrap().verify().unwrap();
    // the blocks of "one" as it was, 16 bytes, and of "none"
    assert_eq!(
        (report.attachments, report.attached, report.detached),
        (3, 21, 48 + 32)
    );
    assert_eq!(report.records, 2);

    // an index whose last attachment is taken away has no section
    let mut w = Writer::append(&path).unwrap();
    for name in ["docs/nine.bin", "one", "two"] {
        assert!(w.detach(name));
    }
    w.publish().unwrap();
    drop(w);
    let index = Index::open(&path).unwrap();
    assert!(!index.root().sections.contains_key(attachment::SECTION));
    assert!(index.attachments().is_empty());
}

#[test]
fn what_cannot_be_attached() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let mut w = Writer::create(&path, header()).unwrap();
    attach(&mut w, "kept", b"kept");
    w.publish().unwrap();
    let before = std::fs::read(&path).unwrap();
    // no name, and a name of too many bytes
    for name in ["", &"a".repeat(65536)] {
        let e = w.attach(name, 1, &mut &b"a"[..]).unwrap_err();
        assert!(e.to_string().contains("cannot have the name"), "{e}");
    }
    // fewer bytes than were said
    let e = w.attach("short", 10, &mut &b"12345"[..]).unwrap_err();
    assert!(e.to_string().contains("ended 5 bytes before its 10"), "{e}");
    assert!(!w.attachments().contains_key("short"));
    // a reader that fails
    struct Fails;
    impl std::io::Read for Fails {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::other("no"))
        }
    }
    let e = w.attach("fails", 10, &mut Fails).unwrap_err();
    assert_eq!(e.status(), 4, "{e}");
    // the writer goes on, and what was not attached left no byte
    attach(&mut w, "after", b"after it");
    // of more bytes than were said, the first are taken
    w.attach("first", 3, &mut &b"12345"[..]).unwrap();
    w.publish().unwrap();
    drop(w);
    assert_eq!(
        attached(&path),
        [
            pair("after", b"after it"),
            pair("first", b"123"),
            pair("kept", b"kept")
        ]
    );
    let after = std::fs::read(&path).unwrap();
    assert_eq!(&after[..before.len()], &before[..]);
    let index = Index::open(&path).unwrap();
    assert_eq!(index.attachments()["after"].offset, before.len() as u64);
    assert_eq!(index.verify().unwrap().detached, 0);
}

#[test]
fn attachments_that_are_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let mut w = Writer::create(&path, header()).unwrap();
    attach(&mut w, "a", b"a as it was");
    attach(&mut w, "b", b"b as it was");
    w.publish().unwrap();
    let published = std::fs::metadata(&path).unwrap().len();

    attach(&mut w, "c", b"c");
    let mark = w.mark();
    attach(&mut w, "a", b"another a");
    assert!(w.detach("b"));
    attach(&mut w, "b", b"another b");
    attach(&mut w, "d", b"d");
    add(&mut w, "s", 2);
    assert!(w.detach("c"));
    let later = w.mark();
    attach(&mut w, "e", b"e");
    // back to the later mark, and then to the one before it
    w.back_to(&later).unwrap();
    let names: Vec<&str> = w.attachments().keys().map(|k| k.as_str()).collect();
    assert_eq!(names, ["a", "b", "d"]);
    w.back_to(&mark).unwrap();
    let names: Vec<&str> = w.attachments().keys().map(|k| k.as_str()).collect();
    assert_eq!(names, ["a", "b", "c"]);
    assert!(w.back_to(&later).is_err());
    attach(&mut w, "f", b"f");
    w.publish().unwrap();
    drop(w);
    assert_eq!(
        attached(&path),
        [
            pair("a", b"a as it was"),
            pair("b", b"b as it was"),
            pair("c", b"c"),
            pair("f", b"f")
        ]
    );
    let index = Index::open(&path).unwrap();
    // what was taken back left no byte: "c" and "f" follow the root
    // that was published, each a block of 40 bytes
    assert_eq!(index.attachments()["c"].offset, published);
    assert_eq!(index.attachments()["f"].offset, published + 40);
    let report = index.verify().unwrap();
    assert_eq!((report.records, report.detached), (0, 0));
}

/// The file at `path` with `change` made to the attachments of a new
/// root, which is written with the codec and not by a writer.
fn rooted(path: &Path, change: impl FnOnce(&mut std::collections::BTreeMap<String, Attachment>)) {
    let (mut root, mut all) = {
        let index = Index::open(path).unwrap();
        (index.root().clone(), index.attachments().clone())
    };
    change(&mut all);
    root.sequence += 1;
    root.sections.insert(
        attachment::SECTION.to_string(),
        attachment::encode(VERSION, &all),
    );
    let mut bytes = std::fs::read(path).unwrap();
    bytes.extend_from_slice(&root.block());
    std::fs::write(path, bytes).unwrap();
}

/// The root says another length of the attachment.
fn set(all: &mut std::collections::BTreeMap<String, Attachment>, name: &str, len: u64) {
    let a = all.get_mut(name).unwrap();
    (a.len, a.stored) = (len, len);
}

#[test]
fn what_check_refuses_of_attachments() {
    let dir = tempfile::tempdir().unwrap();
    let made = dir.path().join("made");
    let mut w = Writer::create(&made, header()).unwrap();
    add(&mut w, "s", 2);
    attach(&mut w, "a", b"the bytes of a");
    attach(&mut w, "b", b"the bytes of b, which are more");
    w.publish().unwrap();
    drop(w);
    let whole = std::fs::read(&made).unwrap();
    let (a, b, segment) = {
        let index = Index::open(&made).unwrap();
        (
            index.attachments()["a"],
            index.attachments()["b"],
            index.root().segments[0].offset,
        )
    };
    let path = dir.path().join("i");
    let why = |change: &dyn Fn(&mut Vec<u8>),
               root: &dyn Fn(&mut std::collections::BTreeMap<String, Attachment>)| {
        let mut bytes = whole.clone();
        change(&mut bytes);
        std::fs::write(&path, bytes).unwrap();
        rooted(&path, root);
        // it is opened, and a search of it is not refused
        let index = Index::open(&path).unwrap();
        index.verify().unwrap_err().to_string()
    };
    let same = |_: &mut Vec<u8>| {};
    // as it is, it is accepted
    std::fs::write(&path, &whole).unwrap();
    rooted(&path, |_| {});
    Index::open(&path).unwrap().verify().unwrap();

    // a byte of an attachment is another, and a byte after it
    let at = a.offset as usize + BLOCK_HEADER_LEN;
    let said = why(&|bytes| bytes[at + 3] ^= 1, &|_| {});
    assert!(said.contains("\"a\" has another CRC-32"), "{said}");
    let said = why(&|bytes| bytes[at + 14] = 1, &|_| {});
    assert!(
        said.contains("\"a\" has bytes that are not zeros"),
        "{said}"
    );
    // the root says another sum, another length, another place
    let said = why(&same, &|all| {
        all.get_mut("b").unwrap().crc ^= 1;
    });
    assert!(said.contains("\"b\" has another CRC-32"), "{said}");
    let said = why(&same, &|all| set(all, "b", 5));
    assert!(said.contains("\"b\" where the file has none"), "{said}");
    let said = why(&same, &|all| set(all, "b", 40));
    assert!(said.contains("\"b\" where the file has none"), "{said}");
    let said = why(&same, &|all| all.get_mut("b").unwrap().offset += 8);
    assert!(said.contains("\"b\" where the file has none"), "{said}");
    // the block of a segment, of the root, and one after the root
    let said = why(&same, &|all| all.get_mut("a").unwrap().offset = segment);
    assert!(said.contains("\"a\" where the file has none"), "{said}");
    let end = whole.len() as u64;
    let said = why(&same, &|all| all.get_mut("a").unwrap().offset = end);
    assert!(said.contains("\"a\" where the file has none"), "{said}");
    // two names for one block
    let said = why(&same, &|all| {
        all.insert("c".into(), a);
    });
    assert!(said.contains("is in the block of another"), "{said}");
    let said = why(&same, &|all| {
        let mut other = b;
        (other.len, other.stored) = (b.len - 1, b.len - 1);
        all.insert("c".into(), other);
    });
    assert!(said.contains("is in the block of another"), "{said}");

    // the bytes of one that the file has not are an error, and no
    // read outside of it
    std::fs::write(&path, &whole).unwrap();
    rooted(&path, |all| all.get_mut("b").unwrap().offset = u64::MAX - 7);
    {
        // the mapping ends here: a system as Windows writes no file
        // again while a mapping of it is open
        let index = Index::open(&path).unwrap();
        assert!(index.attachment("b").is_err());
        assert_eq!(
            index.attachment("a").unwrap().unwrap().bytes().unwrap(),
            &b"the bytes of a"[..]
        );
    }

    // a section that is no table of attachments is no index
    std::fs::write(&path, &whole).unwrap();
    let mut root = Index::open(&path).unwrap().root().clone();
    root.sequence += 1;
    root.sections
        .insert(attachment::SECTION.to_string(), vec![1, 2, 3]);
    let mut bytes = whole.clone();
    bytes.extend_from_slice(&root.block());
    std::fs::write(&path, bytes).unwrap();
    assert_eq!(Index::open(&path).err().unwrap().status(), 3);
}

#[test]
fn a_writer_leaves_out_the_attachments_the_file_has_not() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "s", 2);
    attach(&mut w, "a", b"the bytes of a");
    attach(&mut w, "b", b"the bytes of b");
    w.publish().unwrap();
    drop(w);
    // the root names "b" where the file has no attachment, as after
    // a compaction that kept the section and no block of it
    rooted(&path, |all| all.get_mut("b").unwrap().offset += 8);
    assert!(Index::open(&path).unwrap().verify().is_err());
    // a writer that publishes nothing leaves the file as it is
    let before = std::fs::read(&path).unwrap();
    let w = Writer::append(&path).unwrap();
    let names: Vec<&str> = w.attachments().keys().map(|k| k.as_str()).collect();
    assert_eq!(names, ["a"]);
    drop(w);
    assert_eq!(std::fs::read(&path).unwrap(), before);
    // and one that publishes names those the file has
    let mut w = Writer::append(&path).unwrap();
    w.publish().unwrap();
    drop(w);
    assert_eq!(attached(&path), [pair("a", b"the bytes of a")]);
    // none of them: the section goes
    rooted(&path, |all| set(all, "a", 3));
    let mut w = Writer::append(&path).unwrap();
    assert!(w.attachments().is_empty());
    w.publish().unwrap();
    drop(w);
    let index = Index::open(&path).unwrap();
    index.verify().unwrap();
    assert!(!index.root().sections.contains_key(attachment::SECTION));
}

#[test]
fn a_compaction_keeps_the_attachments_the_root_names() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let mut w = Writer::create(&path, header()).unwrap();
    add(&mut w, "s", 3);
    attach(&mut w, "a", &[1u8; 5000]);
    attach(&mut w, "b", b"b");
    attach(&mut w, "c", &[3u8; 3000]);
    w.publish().unwrap();
    attach(&mut w, "a", b"a now");
    assert!(w.detach("c"));
    add(&mut w, "t", 1);
    w.sections()
        .insert("other".into(), b"kept as it is".to_vec());
    w.publish().unwrap();
    drop(w);
    let before = Index::open(&path).unwrap().verify().unwrap();
    assert_eq!(
        (before.attachments, before.attached, before.detached),
        (2, 6, 32 + 5000 + 32 + 3000)
    );
    let done = compact(&path).unwrap();
    assert_eq!(done.records, 4);
    assert!(done.bytes_after < done.bytes_before - 8000);
    assert_eq!(attached(&path), [pair("a", b"a now"), pair("b", b"b")]);
    let index = Index::open(&path).unwrap();
    let after = index.verify().unwrap();
    assert_eq!(
        (after.attachments, after.attached, after.detached),
        (2, 6, 0)
    );
    assert_eq!((after.records, after.segments), (4, 1));
    assert_eq!(index.root().sections["other"], b"kept as it is");
    drop(index);

    // an index of attachments alone, and one of none
    let only = dir.path().join("only");
    let mut w = Writer::create(&only, header()).unwrap();
    attach(&mut w, "x", b"x");
    w.publish().unwrap();
    assert!(w.detach("x"));
    attach(&mut w, "y", b"y");
    w.publish().unwrap();
    drop(w);
    compact(&only).unwrap();
    assert_eq!(attached(&only), [pair("y", b"y")]);
    let mut w = Writer::append(&only).unwrap();
    assert!(w.detach("y"));
    w.publish().unwrap();
    drop(w);
    compact(&only).unwrap();
    let index = Index::open(&only).unwrap();
    assert!(index.attachments().is_empty());
    assert!(!index.root().sections.contains_key(attachment::SECTION));
}

/// The root in use and the segments it names, as a reader that knows
/// nothing of attachments finds them, which is how aildb 0.3 reads a
/// file: block after block for as long as each is a whole block of a
/// segment or of a root, the last root whose head has its sum, and
/// the head of each segment it names. With the codec alone.
fn as_before_attachments(file: &[u8]) -> (Root, Vec<SegmentHead>) {
    let header = Header::decode(file).unwrap();
    let mut blocks = Vec::new();
    let mut at = HEADER_LEN;
    while let Some(block) = file.get(at..).and_then(BlockHeader::decode) {
        let body = at + BLOCK_HEADER_LEN;
        if block.body_len > (file.len() - body) as u64 {
            break;
        }
        blocks.push((at, block));
        at = body + block.body_len as usize;
    }
    let (at, block) = *blocks
        .iter()
        .rfind(|(at, b)| {
            let body = at + BLOCK_HEADER_LEN;
            b.kind == BlockKind::Root && crc(&file[body..body + b.body_len as usize]) == b.head_crc
        })
        .unwrap();
    let body = at + BLOCK_HEADER_LEN;
    let root = Root::decode(&file[body..body + block.body_len as usize], at as u64).unwrap();
    let heads = root
        .segments
        .iter()
        .map(|s| {
            let (at, block) = *blocks
                .iter()
                .find(|(at, b)| *at as u64 == s.offset && b.kind == BlockKind::Segment)
                .unwrap();
            let head = &file[at + BLOCK_HEADER_LEN..][..block.head_len as usize];
            assert_eq!(crc(head), block.head_crc);
            SegmentHead::decode(head, block.body_len, header.dimension).unwrap()
        })
        .collect();
    (root, heads)
}

#[test]
fn a_reader_that_knows_no_attachment_reads_the_index() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i");
    let mut w = Writer::create(&path, header()).unwrap();
    attach(&mut w, "first", b"before every segment");
    add(&mut w, "a", 2);
    attach(&mut w, "between", &[7u8; 100]);
    add(&mut w, "b", 3);
    attach(&mut w, "empty", b"");
    w.publish().unwrap();
    attach(&mut w, "after", b"after a root");
    add(&mut w, "c", 1);
    w.publish().unwrap();
    drop(w);
    let file = std::fs::read(&path).unwrap();
    let (root, heads) = as_before_attachments(&file);
    assert_eq!((root.sequence, root.live()), (2, 6));
    let records: Vec<u64> = heads.iter().map(|h| h.records).collect();
    assert_eq!(records, [2, 3, 1]);
    // the attachments are a section to it, bytes that it keeps
    assert!(root.sections.contains_key(attachment::SECTION));
    // and the reader of this version has the same root
    let index = Index::open(&path).unwrap();
    assert_eq!(*index.root(), root);
    assert_eq!(index.attachments().len(), 4);
}
