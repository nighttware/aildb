//! The bytes of an attachment as a reader has them: whole, a piece at
//! a time, and as a file that is read and sought in.

use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::Path;

use aildb::format::{Header, Measure};
use aildb::store::{AttachmentReader, Index, Writer, compact};

const MIB: usize = 1 << 20;

/// Bytes of which no run of a few is there twice by a rule that a
/// wrong place would hide.
fn numbered(len: usize) -> Vec<u8> {
    (0..len.div_ceil(4) as u32)
        .flat_map(|i| i.to_le_bytes())
        .take(len)
        .collect()
}

fn made(path: &Path, header: Header, all: &[(&str, &[u8])]) {
    let mut w = Writer::create(path, header).unwrap();
    for (name, bytes) in all {
        w.attach(name, bytes.len() as u64, &mut &bytes[..]).unwrap();
    }
    w.publish().unwrap();
}

fn headers() -> Vec<Header> {
    let one = Header::new(3, Measure::Dot).unwrap();
    vec![one, one.compressed()]
}

#[test]
fn the_bytes_whole_and_a_piece_at_a_time() {
    for header in headers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i");
        for len in [0, 1, MIB - 1, MIB, MIB + 1, 3 * MIB, 3 * MIB + 5] {
            let bytes = numbered(len);
            made(&path, header, &[("a", &bytes)]);
            let index = Index::open(&path).unwrap();
            index.verify().unwrap();
            let payload = index.attachment("a").unwrap().unwrap();
            assert_eq!(payload.len(), len as u64);
            assert_eq!(payload.is_empty(), len == 0);
            assert!(payload.bytes().unwrap() == bytes, "{len}");
            let mut pieces = payload.pieces();
            let mut all = Vec::new();
            while let Some(piece) = pieces.next_piece().unwrap() {
                assert!(!piece.is_empty() && piece.len() <= MIB);
                all.extend_from_slice(piece);
            }
            assert!(all == bytes, "{len}");
            assert!(pieces.next_piece().unwrap().is_none());
        }
    }
}

#[test]
fn it_is_read_and_sought_in_as_a_file_is() {
    for header in headers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i");
        let len = 3 * MIB + 777;
        let bytes = numbered(len);
        made(&path, header, &[("other", b"before it"), ("a", &bytes)]);
        let mut plain = tempfile::tempfile().unwrap();
        plain.write_all(&bytes).unwrap();
        plain.rewind().unwrap();
        let index = Index::open(&path).unwrap();
        assert!(AttachmentReader::new(&index, "b").unwrap().is_none());
        let mut kept = AttachmentReader::new(index, "a").unwrap().unwrap();
        assert_eq!(kept.len(), len as u64);

        // the next places of a generator that is the same each time
        let mut state = 7u64;
        let mut next = |below: u64| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            (state >> 33) % below
        };
        let end = len as i64;
        let mut places = vec![
            SeekFrom::Start(0),
            SeekFrom::Start(MIB as u64 - 3),
            SeekFrom::Current(-9),
            SeekFrom::End(-1),
            SeekFrom::End(0),
            SeekFrom::End(50),
            SeekFrom::Start(2 * MIB as u64),
            SeekFrom::Current(-(MIB as i64) - 1),
        ];
        for _ in 0..200 {
            places.push(SeekFrom::Start(next(len as u64 + 10)));
            places.push(SeekFrom::End(-(next(len as u64) as i64)));
        }
        for to in places {
            assert_eq!(kept.seek(to).unwrap(), plain.seek(to).unwrap(), "{to:?}");
            let want = next(9000);
            let (mut a, mut b) = (Vec::new(), Vec::new());
            Read::by_ref(&mut kept)
                .take(want)
                .read_to_end(&mut a)
                .unwrap();
            Read::by_ref(&mut plain)
                .take(want)
                .read_to_end(&mut b)
                .unwrap();
            assert!(a == b, "{to:?} {want}");
        }
        // a place before the first byte is none, and the one it has stays
        kept.seek(SeekFrom::Start(5)).unwrap();
        for to in [SeekFrom::Current(-6), SeekFrom::End(-end - 1)] {
            assert_eq!(kept.seek(to).unwrap_err().kind(), ErrorKind::InvalidInput);
        }
        assert_eq!(kept.stream_position().unwrap(), 5);
        assert_eq!(kept.read(&mut []).unwrap(), 0);
    }
}

#[test]
fn a_reader_has_its_bytes_when_another_file_takes_the_name() {
    for header in headers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("i");
        let bytes = numbered(2 * MIB + 9);
        made(&path, header, &[("gone", &[1; 99]), ("a", &bytes)]);
        let mut kept = AttachmentReader::new(Index::open(&path).unwrap(), "a")
            .unwrap()
            .unwrap();
        let mut first = vec![0; 100];
        kept.read_exact(&mut first).unwrap();
        let mut w = Writer::append(&path).unwrap();
        w.detach("a");
        w.detach("gone");
        w.publish().unwrap();
        drop(w);
        compact(&path).unwrap();
        assert!(Index::open(&path).unwrap().attachments().is_empty());
        let mut rest = Vec::new();
        kept.read_to_end(&mut rest).unwrap();
        assert!([first, rest].concat() == bytes);
    }
}
