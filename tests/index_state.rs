//! The configuration and the manifest that an index of a directory
//! keeps in its root.

use aildb::index::chunk::Limits;
use aildb::index::state::{Config, Filed, Manifest, Rules};

fn config() -> Config {
    Config {
        model: "models/é.gguf".into(),
        model_sha256: "ab".repeat(32),
        model_bytes: 1 << 33,
        model_modified: 1_800_000_000_123_456_789,
        projector: String::new(),
        projector_bytes: 0,
        projector_modified: 0,
        speech_model: String::new(),
        speech_sha256: String::new(),
        speech_bytes: 0,
        speech_modified: 0,
        image_tokens: 576,
        document_prefix: "search_document: ".into(),
        query_prefix: "search_query: ".into(),
        limits: Limits {
            lines: 40,
            bytes: 1500,
        },
        store: true,
        groups: true,
        integers: false,
    }
}

#[test]
fn a_configuration_reads_back() {
    let c = config();
    assert_eq!(Config::decode(&c.encode()).unwrap(), c);
    // a model of texts is written as the version 1, which an aildb
    // before 0.4.0 reads, and names no projector
    let v: serde_json::Value = serde_json::from_slice(&c.encode()).unwrap();
    assert_eq!(v["version"], 1);
    assert!(v.get("projector").is_none());
    assert!(!c.images());
    // a model with its projector is the version 2, which such an
    // aildb refuses
    let with = Config {
        model_sha256: format!("{}+{}", "ab".repeat(32), "cd".repeat(32)),
        projector: "models/projector é.gguf".into(),
        projector_bytes: 819_395_200,
        projector_modified: -5,
        ..config()
    };
    assert_eq!(Config::decode(&with.encode()).unwrap(), with);
    let v: serde_json::Value = serde_json::from_slice(&with.encode()).unwrap();
    assert_eq!(v["version"], 2);
    assert!(with.images());
    assert_eq!(
        with.engine(&Default::default()).projector,
        Some("models/projector é.gguf".into())
    );
    assert_eq!(c.engine(&Default::default()).projector, None);
    // the most tokens of a picture: 576 is not written, so that an
    // index made before the number could be asked for reads as one
    // of 576, and another number reads back and is given to the
    // engine
    assert!(v.get("image_tokens").is_none());
    assert_eq!(with.engine(&Default::default()).image_tokens, Some(576));
    let fewer = Config {
        image_tokens: 256,
        ..with.clone()
    };
    assert_eq!(Config::decode(&fewer.encode()).unwrap(), fewer);
    let said: serde_json::Value = serde_json::from_slice(&fewer.encode()).unwrap();
    assert_eq!(said["image_tokens"], 256);
    assert_eq!(said["version"], 3);
    assert_eq!(fewer.engine(&Default::default()).image_tokens, Some(256));
    // a number that no run may ask for is of no configuration
    for bad in [
        serde_json::json!(63),
        4097.into(),
        "256".into(),
        (-1).into(),
    ] {
        let mut other = said.clone();
        other["image_tokens"] = bad;
        assert_eq!(
            Config::decode(other.to_string().as_bytes())
                .unwrap_err()
                .status(),
            3
        );
    }
    // the version 2 without its projector, and a version that is
    // not known
    let mut cut = v.clone();
    cut.as_object_mut().unwrap().remove("projector_bytes");
    assert_eq!(
        Config::decode(cut.to_string().as_bytes())
            .unwrap_err()
            .status(),
        3
    );
    // a model of speech is the version 4, which an aildb that
    // knows none refuses, with a projector or without one, and with
    // another number of tokens for a picture, which reads back too
    for base in [config(), with.clone(), fewer.clone()] {
        let heard = Config {
            speech_model: "models/ggml é.bin".into(),
            speech_sha256: "ef".repeat(32),
            speech_bytes: 77_691_713,
            speech_modified: 1_800_000_000_000_000_001,
            ..base
        };
        assert_eq!(Config::decode(&heard.encode()).unwrap(), heard);
        let h: serde_json::Value = serde_json::from_slice(&heard.encode()).unwrap();
        assert_eq!(h["version"], 4);
        assert_eq!(h.get("image_tokens").is_some(), heard.image_tokens != 576);
        assert_eq!(h.get("projector").is_some(), heard.images());
        assert!(heard.speech() && !c.speech() && !with.speech());
        let mut cut = h.clone();
        cut.as_object_mut().unwrap().remove("speech_sha256");
        assert_eq!(
            Config::decode(cut.to_string().as_bytes())
                .unwrap_err()
                .status(),
            3
        );
    }
    // the version 4 without a model of speech, and a version that
    // is not known
    for version in [4, 5] {
        let mut other = v.clone();
        other["version"] = version.into();
        assert_eq!(
            Config::decode(other.to_string().as_bytes())
                .unwrap_err()
                .status(),
            3
        );
    }
    assert_eq!(Config::decode(b"{}").unwrap_err().status(), 3);
    assert_eq!(Config::decode(b"not json").unwrap_err().status(), 3);
    let other = String::from_utf8(c.encode())
        .unwrap()
        .replace("\"version\":1", "\"version\":2");
    assert_eq!(Config::decode(other.as_bytes()).unwrap_err().status(), 3);
}

/// A build of 0.4.0 from before the most tokens of a picture could
/// be asked for, as the revision 341a76c, reads a configuration only
/// if its member `version` is 1 or 2 (`Config::decode` there: `let
/// with = v["version"] == json!(2); if v["version"] != json!(1) &&
/// !with { return Err(bad()); }`), reads no member `image_tokens`
/// and writes none. One of the version 2 with a number that is not
/// 576 it would take, embed a picture as 576 tokens into, and write
/// again without the number: the index would have pictures of two
/// kinds and say 576. So the version of such a configuration is one
/// that build refuses, and no writer of it appends to the index.
#[test]
fn a_build_that_knows_no_number_of_tokens_refuses_an_index_of_another() {
    // what that build takes: the two versions it compares with
    let taken_before = |bytes: &[u8]| {
        let v: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        v["version"] == serde_json::json!(1) || v["version"] == serde_json::json!(2)
    };
    let with = Config {
        model_sha256: format!("{}+{}", "ab".repeat(32), "cd".repeat(32)),
        projector: "projector.gguf".into(),
        projector_bytes: 7,
        projector_modified: 9,
        ..config()
    };
    // 576, with and without a projector, is what it reads, byte for
    // byte what it wrote
    assert!(taken_before(&with.encode()));
    assert!(taken_before(&config().encode()));
    assert!(
        !String::from_utf8(with.encode())
            .unwrap()
            .contains("image_tokens")
    );
    // every other number of a model with its projector is refused
    for tokens in [64, 575, 577, 4096] {
        let other = Config {
            image_tokens: tokens,
            ..with.clone()
        };
        let bytes = other.encode();
        assert!(!taken_before(&bytes), "{tokens}");
        let v: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(
            (&v["version"], &v["image_tokens"]),
            (&3.into(), &tokens.into())
        );
        assert_eq!(Config::decode(&bytes).unwrap(), other);
    }
    // a model of texts embeds no picture, so its number is of no
    // record: its configuration stays one that every aildb reads
    let texts = Config {
        image_tokens: 64,
        ..config()
    };
    let v: serde_json::Value = serde_json::from_slice(&texts.encode()).unwrap();
    assert_eq!(v["version"], 1);
    assert_eq!(Config::decode(&texts.encode()).unwrap(), texts);
    // the version 2 with a number, which a build of 2026-12-16
    // wrote before the version 3 was, reads as that number, and is
    // written as the version 3
    let mut v: serde_json::Value = serde_json::from_slice(&with.encode()).unwrap();
    v["image_tokens"] = 64.into();
    let read = Config::decode(v.to_string().as_bytes()).unwrap();
    assert_eq!(read.image_tokens, 64);
    assert!(!taken_before(&read.encode()));
    // and the version 2 without one reads as 576
    assert_eq!(Config::decode(&with.encode()).unwrap().image_tokens, 576);
}

/// The engine of the tests that embeds images without a projector
/// has the version 3 for another number too, with a projector of no
/// name.
#[cfg(feature = "fake-embedder")]
#[test]
fn the_engine_of_the_tests_has_the_version_of_its_number() {
    let c = Config {
        model: "fake-images:8".into(),
        image_tokens: 64,
        ..config()
    };
    assert!(c.images());
    let v: serde_json::Value = serde_json::from_slice(&c.encode()).unwrap();
    assert_eq!((&v["version"], &v["projector"]), (&3.into(), &"".into()));
    assert_eq!(Config::decode(&c.encode()).unwrap(), c);
}

#[test]
fn what_makes_the_records_of_an_index_others() {
    let c = config();
    let same = |change: fn(&mut Config)| {
        let mut other = config();
        change(&mut other);
        c.same_records(&other)
    };
    // where the model file is, and what a search or a new segment uses
    assert!(same(|c| c.model = "elsewhere.gguf".into()));
    assert!(same(|c| c.model_modified += 1));
    assert!(same(|c| c.query_prefix = "q: ".into()));
    assert!(same(|c| c.groups = false));
    assert!(same(|c| c.integers = true));
    // the model of speech, which is of the recordings alone
    assert!(same(|c| c.speech_model = "ggml-base.bin".into()));
    assert!(same(|c| c.speech_sha256 = "ef".repeat(32)));
    // what the vectors and the records are made of
    assert!(!same(|c| c.model_sha256 = "cd".repeat(32)));
    assert!(!same(|c| c.document_prefix = "d: ".into()));
    assert!(!same(|c| c.limits.lines = 10));
    assert!(!same(|c| c.limits.bytes = 500));
    assert!(!same(|c| c.store = false));
    // the most tokens of a picture make another vector of a picture,
    // and nothing of a model that embeds none
    assert!(same(|c| c.image_tokens = 256));
    let with = Config {
        model_sha256: format!("{}+{}", "ab".repeat(32), "cd".repeat(32)),
        projector: "projector.gguf".into(),
        ..config()
    };
    let fewer = Config {
        image_tokens: 256,
        ..with.clone()
    };
    assert!(with.same_records(&with.clone()));
    assert!(!with.same_records(&fewer));
    assert!(!fewer.same_records(&with));
}

#[test]
fn a_manifest_reads_back() {
    let mut m = Manifest {
        run: 1_800_000_000_000_000_001,
        ..Default::default()
    };
    m.files.insert(
        "src/ação \"x\".rs".into(),
        Filed {
            bytes: 12,
            modified: -5,
            sha256: "00".repeat(32),
            chunks: 3,
        },
    );
    m.files.insert(
        "big.bin".into(),
        Filed {
            bytes: 1 << 40,
            modified: 7,
            sha256: String::new(),
            chunks: 0,
        },
    );
    assert_eq!(Manifest::decode(&m.encode()).unwrap(), m);
    assert_eq!(Manifest::decode(b"[]").unwrap_err().status(), 3);
    assert_eq!(
        Manifest::decode(br#"{"version":1,"run":"1","files":[["a",1]]}"#)
            .unwrap_err()
            .status(),
        3
    );
}

#[test]
fn the_rules_of_a_manifest() {
    // a manifest of aildb 0.3.0 names none, and is of the rules 0
    let old = br#"{"version":1,"run":"5","files":[["a.pdf",1,"2","",0]]}"#;
    assert_eq!(Rules::decode(old).unwrap(), Rules::default());
    assert_eq!(Manifest::decode(old).unwrap().files.len(), 1);
    // a manifest is made as a program written for that version makes
    // one, and written alone it is as that version wrote it
    let m = Manifest {
        run: 5,
        files: Default::default(),
    };
    assert_eq!(m.encode(), br#"{"version":1,"run":"5","files":[]}"#);
    let mut rules = Rules {
        number: 1,
        ..Default::default()
    };
    let written = String::from_utf8(m.encode_with(&rules)).unwrap();
    assert!(written.contains("\"rules\":1") && !written.contains("stale"));
    assert_eq!(Rules::decode(written.as_bytes()).unwrap(), rules);
    assert_eq!(Manifest::decode(written.as_bytes()).unwrap(), m);
    rules.stale.insert("b/ç.pdf".into());
    rules.stale.insert("long.txt".into());
    let written = m.encode_with(&rules);
    assert_eq!(Rules::decode(&written).unwrap(), rules);
    assert_eq!(Manifest::decode(&written).unwrap(), m);
    for bad in [
        &br#"{"version":1,"run":"5","rules":"1","files":[]}"#[..],
        br#"{"version":1,"run":"5","rules":1,"stale":"a","files":[]}"#,
        br#"{"version":1,"run":"5","rules":1,"stale":[1],"files":[]}"#,
        br#"{"version":1,"run":"5","rules":2,"partial":"a","files":[]}"#,
        br#"{"version":1,"run":"5","rules":2,"partial":[["a.pdf"]],"files":[]}"#,
        br#"{"version":1,"run":"5","rules":2,"partial":[[1,[2]]],"files":[]}"#,
        br#"{"version":1,"run":"5","rules":2,"partial":[["a.pdf",["2"]]],"files":[]}"#,
    ] {
        assert_eq!(Rules::decode(bad).unwrap_err().status(), 3);
    }
}

#[test]
fn the_pages_of_a_pdf_file_that_were_not_read() {
    let m = Manifest {
        run: 5,
        files: Default::default(),
    };
    // the rules 2 say them, also when there are none
    let mut rules = Rules {
        number: 2,
        ..Default::default()
    };
    let written = String::from_utf8(m.encode_with(&rules)).unwrap();
    assert!(written.contains("\"partial\":[]"), "{written}");
    assert_eq!(Rules::decode(written.as_bytes()).unwrap(), rules);
    rules.partial.insert("b/ç.pdf".into(), vec![2, 7, 19]);
    rules.partial.insert("a.pdf".into(), vec![1]);
    let written = m.encode_with(&rules);
    assert_eq!(Rules::decode(&written).unwrap(), rules);
    assert_eq!(Manifest::decode(&written).unwrap(), m);
    // the rules before did not, and a manifest of them names none
    let before = Rules {
        number: 1,
        ..Default::default()
    };
    assert!(
        !String::from_utf8(m.encode_with(&before))
            .unwrap()
            .contains("partial")
    );
    // aildb 0.3.1 writes the number it found and nothing of the
    // pages: such a manifest is of the rules 1, whose PDF files are
    // read for them
    let kept = br#"{"version":1,"run":"5","rules":2,"files":[]}"#;
    assert_eq!(Rules::decode(kept).unwrap(), before);
}

#[test]
fn the_pictures_that_a_model_of_texts_left_out() {
    let m = Manifest {
        run: 5,
        files: Default::default(),
    };
    // a manifest that has none does not name them
    let mut rules = Rules {
        number: 3,
        ..Default::default()
    };
    let written = String::from_utf8(m.encode_with(&rules)).unwrap();
    assert!(!written.contains("pictures"), "{written}");
    assert_eq!(Rules::decode(written.as_bytes()).unwrap(), rules);
    rules.pictures.insert("b/ç.png".into());
    rules.pictures.insert("a.jpeg".into());
    let written = String::from_utf8(m.encode_with(&rules)).unwrap();
    assert!(
        written.contains(r#""pictures":["a.jpeg","b/ç.png"]"#),
        "{written}"
    );
    assert_eq!(Rules::decode(written.as_bytes()).unwrap(), rules);
    assert_eq!(Manifest::decode(written.as_bytes()).unwrap(), m);
    // and the recordings that an index without a model of speech
    // left out, as the pictures are
    assert!(!written.contains("recordings"), "{written}");
    rules.recordings.insert("talks/ç.mp3".into());
    rules.recordings.insert("a.webm".into());
    let written = String::from_utf8(m.encode_with(&rules)).unwrap();
    assert!(
        written.contains(r#""recordings":["a.webm","talks/ç.mp3"]"#),
        "{written}"
    );
    assert_eq!(Rules::decode(written.as_bytes()).unwrap(), rules);
    let bad = br#"{"version":1,"run":"5","rules":3,"partial":[],"readers":{},"recordings":[1],"files":[]}"#;
    assert_eq!(Rules::decode(bad).unwrap_err().status(), 3);
    for bad in [
        &br#"{"version":1,"run":"5","rules":3,"partial":[],"readers":{},"pictures":"a","files":[]}"#[..],
        br#"{"version":1,"run":"5","rules":3,"partial":[],"readers":{},"pictures":[1],"files":[]}"#,
    ] {
        assert_eq!(Rules::decode(bad).unwrap_err().status(), 3);
    }
}
