//! The header of a file and a block header, `docs/format.md`.

use aildb::format::bytes::crc;
use aildb::format::{BlockHeader, BlockKind, Header, Measure};

#[test]
fn header_round_trip() {
    let h = Header::new(768, Measure::L2).unwrap();
    let b = h.encode();
    assert_eq!(Header::decode(&b).unwrap(), h);
    // the bytes as docs/format.md lays them
    assert_eq!(&b[..8], &[0x89, 0x41, 0x49, 0x4C, 0x44, 0x42, 0x0D, 0x0A]);
    assert_eq!(&b[8..24], &[1, 0, 0, 0, 0, 3, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(&b[28..], &[0, 0, 0, 0]);
}

#[test]
fn the_header_of_the_second_version() {
    let one = Header::new(768, Measure::L2).unwrap();
    assert_eq!(one.version, 1);
    let two = one.compressed();
    assert_eq!((two.version, two.dimension), (2, 768));
    let b = two.encode();
    assert_eq!(Header::decode(&b).unwrap(), two);
    // the version and the sum are all that differs
    assert_eq!(b[8], 2);
    assert_eq!(b[9..24], one.encode()[9..24]);
}

#[test]
fn header_refused() {
    let good = Header::new(3, Measure::Cosine).unwrap().encode();
    let fix = |b: &mut [u8; 32]| {
        let s = crc(&b[..24]);
        b[24..28].copy_from_slice(&s.to_le_bytes());
    };
    let msg = |b: &[u8]| Header::decode(b).unwrap_err().to_string();
    assert_eq!(msg(&good[..31]), "the file is shorter than a header");
    let mut b = good;
    b[0] = 0;
    assert_eq!(msg(&b), "the file does not start as an index of aildb");
    let mut b = good;
    b[8] = 3;
    assert_eq!(
        msg(&b),
        "the file has the version 3, and this aildb reads the versions 1 and 2"
    );
    let mut b = good;
    b[12] = 4;
    assert_eq!(msg(&b), "the header has another CRC-32 than it says");
    let mut b = good;
    b[12..16].copy_from_slice(&0u32.to_le_bytes());
    fix(&mut b);
    assert_eq!(msg(&b), "the dimension 0 is not 1 to 65536");
    let mut b = good;
    b[12..16].copy_from_slice(&65537u32.to_le_bytes());
    fix(&mut b);
    assert_eq!(msg(&b), "the dimension 65537 is not 1 to 65536");
    let mut b = good;
    b[16] = 3;
    fix(&mut b);
    assert_eq!(msg(&b), "the header has a measure that is not known");
    let mut b = good;
    b[20] = 1;
    fix(&mut b);
    assert_eq!(
        msg(&b),
        "the header has bytes that are not zeros where zeros are"
    );
    let mut b = good;
    b[31] = 1;
    assert_eq!(
        msg(&b),
        "the header has bytes that are not zeros where zeros are"
    );
}

#[test]
fn block_header_round_trip_and_refusals() {
    let h = BlockHeader {
        kind: BlockKind::Root,
        body_len: 64,
        head_len: 64,
        head_crc: 0xDEADBEEF,
    };
    let b = h.encode();
    assert_eq!(BlockHeader::decode(&b), Some(h));
    assert_eq!(BlockHeader::decode(&b[..31]), None);
    let resum = |b: &mut [u8; 32]| {
        let s = crc(&b[..28]);
        b[28..].copy_from_slice(&s.to_le_bytes());
    };
    // each byte of it is summed
    for i in 0..32 {
        let mut c = b;
        c[i] ^= 1;
        assert_eq!(BlockHeader::decode(&c), None, "byte {i}");
    }
    let mut c = b;
    c[4] = 3; // a kind that is not known
    resum(&mut c);
    assert_eq!(BlockHeader::decode(&c), None);
    let mut c = b;
    c[8] = 68; // a body that is no multiple of 8
    resum(&mut c);
    assert_eq!(BlockHeader::decode(&c), None);
    let mut c = b;
    c[16] = 72; // a head longer than the body
    resum(&mut c);
    assert_eq!(BlockHeader::decode(&c), None);
}
