//! Deterministic regression test for a concurrent index rebuild
//! between embedding a query and opening the index for scoring.
//!
//! Uses process-global `hook::then`, so this test is alone in its file.
#![cfg(all(feature = "fake-embedder", feature = "failpoints"))]

mod common;

use aildb::index::{Options, Texts, run};

fn picture(words: &str) -> Vec<u8> {
    let mut bytes = common::png_head(64, 64);
    bytes.extend_from_slice(format!(" {words} ").as_bytes());
    bytes
}

#[test]
fn concurrent_rebuild_between_embedding_and_scoring_is_refused() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("pump.png"), picture("centrifugal pump")).unwrap();
    std::fs::write(dir.join("item.txt"), b"initial text\n").unwrap();

    let img_opts = Options {
        model: Some("fake-images:32".into()),
        ..Default::default()
    };
    run(&dir, &img_opts, &mut |_| {}).unwrap();

    // 1. Concurrent rebuild to a same-dimension text-only model
    // between embedding and scoring must be rejected (status 3).
    let mut texts = Texts::open(&dir, &Default::default()).unwrap();
    let swap_dir = dir.clone();
    aildb::hook::then("after-query-embed", move || {
        std::fs::write(swap_dir.join("new.txt"), b"only in replacement\n").unwrap();
        let text_only = Options {
            model: Some("fake:32".into()),
            ..Default::default()
        };
        run(&swap_dir, &text_only, &mut |_| {}).unwrap();
    });
    let err = texts
        .query_image_with_index(&dir, &picture("centrifugal pump"))
        .err()
        .expect("concurrent incompatible rebuild must fail");
    assert_eq!(err.status(), 3, "{err}");
    assert!(
        err.to_string().contains("rebuilt with another model"),
        "{err}"
    );

    // Restore multimodal index and test a concurrent image_tokens change
    // (same model & dimension, incompatible picture tokens: 576 -> 64).
    run(&dir, &img_opts, &mut |_| {}).unwrap();
    let mut texts = Texts::open(&dir, &Default::default()).unwrap();
    let swap_dir = dir.clone();
    aildb::hook::then("after-query-embed", move || {
        let fewer_tokens = Options {
            engine: aildb::embed::Options {
                image_tokens: Some(64),
                ..Default::default()
            },
            ..Default::default()
        };
        run(&swap_dir, &fewer_tokens, &mut |_| {}).unwrap();
    });
    let err = texts
        .query_image_with_index(&dir, &picture("centrifugal pump"))
        .err()
        .expect("concurrent incompatible rebuild must fail");
    assert_eq!(err.status(), 3, "{err}");
    assert!(
        err.to_string().contains("rebuilt with another model"),
        "{err}"
    );

    // 3. A concurrent append under the exact same model and
    // image_tokens succeeds cleanly.
    let mut texts = Texts::open(&dir, &Default::default()).unwrap();
    let append_dir = dir.clone();
    aildb::hook::then("after-query-embed", move || {
        std::fs::write(append_dir.join("valve.png"), picture("brass valve")).unwrap();
        run(&append_dir, &Options::default(), &mut |_| {}).unwrap();
    });
    let (vector, index) = texts
        .query_image_with_index(&dir, &picture("centrifugal pump"))
        .unwrap();
    assert_eq!(vector.len(), 32);
    assert!(index.root().live() >= 3);
}
