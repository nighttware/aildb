//! The attachments of a root as bytes: the section that names them
//! and the block of one (`docs/format.md`, "Attachments").

use std::collections::BTreeMap;

use aildb::format::attachment::{self, Attachment};
use aildb::format::{BlockHeader, BlockKind};

fn table(all: &[(&str, u64, u64, u32)]) -> BTreeMap<String, Attachment> {
    all.iter()
        .map(|&(name, offset, len, crc)| (name.to_string(), Attachment { offset, len, crc }))
        .collect()
}

fn why(section: &[u8]) -> String {
    attachment::decode(section).unwrap_err().to_string()
}

#[test]
fn the_section_as_bytes() {
    assert_eq!(attachment::encode(&BTreeMap::new()), [0u8; 8]);
    assert_eq!(attachment::decode(&[0u8; 8]).unwrap(), BTreeMap::new());
    let all = table(&[("b/long name.txt", 32, 5, 0xDEADBEEF), ("a", 4096, 0, 7)]);
    let bytes = attachment::encode(&all);
    #[rustfmt::skip]
    let want: Vec<u8> = [
        // two attachments
        &[2u8, 0, 0, 0, 0, 0, 0, 0][..],
        // "a": the length of the name, the name, zeros to 8
        &[1, 0, b'a', 0, 0, 0, 0, 0],
        &4096u64.to_le_bytes(), &0u64.to_le_bytes(), &7u32.to_le_bytes(), &[0; 4],
        // 15 bytes of a name after 2 of its length are 17, and 24
        &[15, 0], b"b/long name.txt", &[0; 7],
        &32u64.to_le_bytes(), &5u64.to_le_bytes(), &0xDEADBEEFu32.to_le_bytes(), &[0; 4],
    ]
    .concat();
    assert_eq!(bytes, want);
    assert_eq!(attachment::decode(&bytes).unwrap(), all);
}

#[test]
fn sections_that_are_refused() {
    let all = table(&[("a", 32, 5, 1), ("b", 72, 9, 2)]);
    let bytes = attachment::encode(&all);
    // cut anywhere, and with bytes after the last
    for end in 0..bytes.len() {
        assert!(attachment::decode(&bytes[..end]).is_err(), "{end}");
    }
    let mut more = bytes.clone();
    more.extend_from_slice(&[0; 8]);
    assert!(why(&more).contains("bytes after the last"));
    // a number of attachments that the section has no room for
    let mut many = bytes.clone();
    many[..8].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(why(&many).contains("end too early"));
    // the same name twice, the names out of order, and no name
    let mut twice = bytes.clone();
    twice[42] = b'a';
    assert!(why(&twice).contains("distinct and in order"));
    let mut order = bytes.clone();
    order[10] = b'c';
    assert!(why(&order).contains("distinct and in order"));
    let mut unnamed = bytes.clone();
    unnamed[8] = 0;
    assert!(attachment::decode(&unnamed).is_err());
    // a name that is not UTF-8, and bytes where zeros are
    let mut name = bytes.clone();
    name[10] = 0xFF;
    assert!(why(&name).contains("not UTF-8"));
    let mut zeros = bytes.clone();
    zeros[36] = 1;
    assert!(why(&zeros).contains("not zeros"));
    let mut pad = bytes;
    pad[12] = 1;
    assert!(attachment::decode(&pad).is_err());
}

#[test]
fn the_block_of_an_attachment() {
    for (len, body) in [(0u64, 0u64), (1, 8), (8, 8), (9, 16), (4096, 4096)] {
        let header = attachment::block_header(len);
        assert_eq!(
            header,
            BlockHeader {
                kind: BlockKind::Segment,
                body_len: body,
                head_len: 0,
                head_crc: 0,
            }
        );
        assert!(attachment::is_block(&header));
        // it is a block header as any other
        assert_eq!(BlockHeader::decode(&header.encode()), Some(header));
    }
    // a block with a head is one of a segment, and a root is none
    let mut other = attachment::block_header(64);
    other.head_len = 16;
    assert!(!attachment::is_block(&other));
    let mut other = attachment::block_header(64);
    other.kind = BlockKind::Root;
    assert!(!attachment::is_block(&other));
    assert!(attachment::name_is_valid("a"));
    assert!(attachment::name_is_valid(&"é".repeat(32767)));
    assert!(!attachment::name_is_valid(""));
    assert!(!attachment::name_is_valid(&"a".repeat(65536)));
}
