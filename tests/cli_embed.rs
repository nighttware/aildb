//! `aildb embed`, with the engine of the tests: a line for each text,
//! and the failures of an engine as status 7. The tests that need the
//! engine of the tests are compiled with the feature `fake-embedder`.

mod common;

use common::aildb;

fn embed(args: &[&str]) -> common::Ran {
    let mut all: Vec<&std::ffi::OsStr> = vec!["embed".as_ref()];
    all.extend(args.iter().map(std::ffi::OsStr::new));
    aildb(&all)
}

#[cfg(feature = "fake-embedder")]
#[test]
fn a_line_for_each_text() {
    let r = embed(&["-m", "fake:4", "one two", "two one", ""]);
    assert_eq!(r.err, "");
    assert_eq!(r.code, Some(0));
    let lines: Vec<&str> = r.out.lines().collect();
    assert_eq!(lines.len(), 3);
    // the same words are the same vector, whatever their order
    assert_eq!(lines[0], lines[1]);
    assert_eq!(lines[2], "{\"vector\":[1,0,0,0]}");
    for line in &lines {
        let v: serde_json::Value = serde_json::from_str(line).unwrap();
        assert_eq!(v["vector"].as_array().unwrap().len(), 4);
    }
    // a prefix is a part of the text
    let with = embed(&["-m", "fake:4", "-p", "zebra ", "one two"]);
    let plain = embed(&["-m", "fake:4", "zebra one two"]);
    assert_eq!(with.out, plain.out);
    assert_ne!(with.out.lines().next().unwrap(), lines[0]);
}

#[cfg(feature = "fake-embedder")]
#[test]
fn the_texts_of_the_standard_input() {
    use std::io::Write;
    use std::process::{Command, Stdio};
    let mut child = Command::new(env!("CARGO_BIN_EXE_aildb"))
        .args(["embed", "-m", "fake:3"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"alpha\n\nalpha beta\n")
        .unwrap();
    let o = child.wait_with_output().unwrap();
    assert_eq!(o.status.code(), Some(0));
    assert_eq!(String::from_utf8(o.stdout).unwrap().lines().count(), 3);
}

#[cfg(feature = "fake-embedder")]
#[test]
fn an_engine_that_fails_is_status_7() {
    let r = embed(&["-m", "fake:4", "good", "fail-embedding"]);
    assert_eq!(r.code, Some(7));
    assert_eq!(r.err, "aildb: the fake engine was asked to fail\n");
    let r = embed(&["-m", "fake:0", "x"]);
    assert_eq!(r.code, Some(7));
    assert_eq!(
        r.err,
        "aildb: fake:0 is no model of the fake engine: the dimension is 1 to 4096\n"
    );
}

/// The executable that is distributed has no engine of the tests: the
/// name is taken for a file.
#[cfg(not(feature = "fake-embedder"))]
#[test]
fn no_fake_engine_without_the_feature() {
    let r = embed(&["-m", "fake:4", "x"]);
    assert_eq!(r.code, Some(7));
    assert_eq!(r.out, "");
    assert!(
        r.err.starts_with("aildb: cannot read the model fake:4: "),
        "{}",
        r.err
    );
}

#[cfg(feature = "llama")]
#[test]
fn files_that_are_no_model() {
    let dir = tempfile::tempdir().unwrap();
    let text = common::write(dir.path(), "m.gguf", b"this is no model at all");
    let r = embed(&["-m", text.to_str().unwrap(), "x"]);
    assert_eq!(r.code, Some(7));
    assert_eq!(
        r.err,
        format!("aildb: the model {} is no file of GGUF\n", text.display())
    );
    // the magic of GGUF and nothing that follows it
    let cut = common::write(dir.path(), "cut.gguf", b"GGUF\x03\x00\x00\x00");
    let r = embed(&["-m", cut.to_str().unwrap(), "x"]);
    assert_eq!(r.code, Some(7));
    assert!(
        r.err
            .starts_with(&format!("aildb: cannot load the model {}: ", cut.display())),
        "{}",
        r.err
    );
    // the reason is what llama.cpp logged of the file, and not only
    // that it gave no model
    assert!(
        r.err.contains("gguf_init") && !r.err.contains("null result"),
        "{}",
        r.err
    );
    let r = embed(&["x"]);
    assert_eq!(r.code, Some(2));
}

#[cfg(feature = "llama")]
#[test]
fn the_devices_of_the_engine() {
    let r = aildb(&["devices".as_ref()]);
    assert_eq!(r.err, "");
    assert_eq!(r.code, Some(0));
    let devices: Vec<serde_json::Value> = r
        .out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    // every build has the processor, and each device its name and kind
    assert!(devices.iter().any(|d| d["kind"] == "cpu"));
    for d in &devices {
        assert!(!d["name"].as_str().unwrap().is_empty());
        assert!(d["memory"].is_u64() && d["backend"].is_string());
    }
    // a device that is not there is refused before the model is read,
    // with the names of those that are
    let dir = tempfile::tempdir().unwrap();
    let cut = common::write(dir.path(), "cut.gguf", b"GGUF\x03\x00\x00\x00");
    let r = embed(&["-m", cut.to_str().unwrap(), "--device", "Warp9", "x"]);
    assert_eq!(r.code, Some(7));
    let first = devices[0]["name"].as_str().unwrap();
    assert!(
        r.err
            .starts_with("aildb: this aildb has no device Warp9; it has ")
            && r.err.contains(first),
        "{}",
        r.err
    );
    // the variable names the device where no option does
    let model = cut.to_str().unwrap();
    let named = [("AILDB_DEVICE", "Warp9")];
    let args: [&std::ffi::OsStr; 4] = ["embed", "-m", model, "x"].map(std::ffi::OsStr::new);
    let by_variable = common::aildb_env(&args, &named);
    assert_eq!(by_variable.code, Some(7));
    assert_eq!(by_variable.err, r.err);
    // the option goes before it: the device is there, and the model
    // is what fails
    let args: [&std::ffi::OsStr; 6] =
        ["embed", "-m", model, "--device", "cpu", "x"].map(std::ffi::OsStr::new);
    let by_option = common::aildb_env(&args, &named);
    assert_eq!(by_option.code, Some(7));
    assert!(
        by_option
            .err
            .starts_with(&format!("aildb: cannot load the model {}: ", cut.display())),
        "{}",
        by_option.err
    );
    // and a command that embeds nothing does not read it
    let listed = common::aildb_env(&["devices".as_ref()], &named);
    assert_eq!(listed.code, Some(0));
    assert_eq!(listed.out.lines().count(), devices.len());
}

#[cfg(feature = "fake-embedder")]
#[test]
fn a_line_for_each_image_after_the_texts() {
    let dir = tempfile::tempdir().unwrap();
    // the engine of the tests embeds the words that the bytes of an
    // image have
    let mut zebra = common::png_head(8, 8);
    zebra.extend_from_slice(b" zebra stripes ");
    let mut nail = common::png_head(8, 8);
    nail.extend_from_slice(b" hammer nail ");
    let zebra_at = common::write(dir.path(), "zebra.png", &zebra);
    let nail_at = common::write(dir.path(), "nail.jpg", &nail);
    let (zebra_at, nail_at) = (zebra_at.to_str().unwrap(), nail_at.to_str().unwrap());
    let r = embed(&[
        "-m",
        "fake-images:16",
        "--image",
        zebra_at,
        "PNG IHDR zebra stripes",
        "--image",
        nail_at,
    ]);
    assert_eq!((r.err.as_str(), r.code), ("", Some(0)));
    let lines: Vec<&str> = r.out.lines().collect();
    // the text, then the images in their order
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0], lines[1]);
    assert_ne!(lines[1], lines[2]);
    // with an image, no text is read from the standard input: the
    // command ends though nothing closes it
    let r = embed(&["-m", "fake-images:16", "--image", zebra_at]);
    assert_eq!((r.code, r.out.lines().count()), (Some(0), 1));

    // a model that embeds no image says so, with the status of the
    // engine, after the lines of the texts
    let r = embed(&["-m", "fake:16", "a text", "--image", zebra_at]);
    assert_eq!(r.code, Some(7));
    assert_eq!(r.out.lines().count(), 1);
    assert!(r.err.contains("the model embeds no image"), "{}", r.err);
    // an image that is not there is said before a model is loaded
    let none = dir.path().join("none.png");
    let r = embed(&["-m", "fake:0", "--image", none.to_str().unwrap()]);
    assert_eq!(r.code, Some(4), "{}", r.err);
    assert!(r.err.contains("none.png"), "{}", r.err);
    assert_eq!(r.out, "");
}

/// With a model of images and its projector:
/// `AILDB_TEST_MODEL=FILE AILDB_TEST_PROJECTOR=FILE cargo test -- --ignored`.
/// Without the projector it does nothing, so that `make test-model`
/// of a model of texts passes.
#[cfg(feature = "llama")]
#[test]
#[ignore = "needs a model of images and its projector, named by AILDB_TEST_MODEL and AILDB_TEST_PROJECTOR"]
fn a_model_of_images() {
    let model = std::env::var("AILDB_TEST_MODEL").expect("AILDB_TEST_MODEL names no model file");
    let Ok(projector) = std::env::var("AILDB_TEST_PROJECTOR") else {
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    const WHITE: [u8; 3] = [255, 255, 255];
    let pictures = [
        (
            "circle.png",
            common::png_file(224, 224, |x, y| {
                let (dx, dy) = (i64::from(x) - 112, i64::from(y) - 112);
                if dx * dx + dy * dy < 80 * 80 {
                    [220, 20, 20]
                } else {
                    WHITE
                }
            }),
        ),
        (
            "square.png",
            common::png_file(224, 224, |x, y| {
                let inside = (50..174).contains(&x) && (50..174).contains(&y);
                if inside { [20, 40, 220] } else { WHITE }
            }),
        ),
        (
            "triangle.png",
            common::png_file(224, 224, |x, y| {
                let inside = (40..190).contains(&y) && x.abs_diff(112) < (y - 40) / 2;
                if inside { [20, 170, 40] } else { WHITE }
            }),
        ),
    ];
    let texts = ["a red circle", "a blue square", "a green triangle"];
    let mut args = vec!["-m", &model, "--projector", &projector, "--device", "cpu"];
    let files: Vec<String> = pictures
        .iter()
        .map(|(name, bytes)| {
            common::write(dir.path(), name, bytes)
                .to_str()
                .unwrap()
                .to_string()
        })
        .collect();
    for file in &files {
        args.extend(["--image", file]);
    }
    args.extend(texts);
    let r = embed(&args);
    // nothing but the lines: llama.cpp and its reader of images say
    // nothing on the standard error
    assert_eq!((r.err.as_str(), r.code), ("", Some(0)));
    let vectors: Vec<Vec<f64>> = r
        .out
        .lines()
        .map(|line| {
            let v: serde_json::Value = serde_json::from_str(line).unwrap();
            let v: Vec<f64> = v["vector"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_f64().unwrap())
                .collect();
            let length = v.iter().map(|x| x * x).sum::<f64>().sqrt();
            v.iter().map(|x| x / length).collect()
        })
        .collect();
    assert_eq!(vectors.len(), 6);
    assert!(vectors.iter().all(|v| v.len() == vectors[0].len()));
    // each picture is nearest the text that says what it shows, and
    // by more than a little
    for picture in 0..3 {
        let near: Vec<f64> = (0..3)
            .map(|text| {
                vectors[3 + picture]
                    .iter()
                    .zip(&vectors[text])
                    .map(|(a, b)| a * b)
                    .sum()
            })
            .collect();
        for text in 0..3 {
            if text != picture {
                assert!(
                    near[picture] > near[text] + 0.05,
                    "{}: {near:?}",
                    pictures[picture].0
                );
            }
        }
    }
    // a file that is no picture, and a model without its projector
    let bad = common::write(dir.path(), "bad.png", b"no picture");
    let r = embed(&[
        "-m",
        &model,
        "--projector",
        &projector,
        "--device",
        "cpu",
        "--image",
        bad.to_str().unwrap(),
    ]);
    assert_eq!(r.code, Some(7));
    assert!(r.err.contains("could not read an image"), "{}", r.err);
    let r = embed(&["-m", &model, "--device", "cpu", "--image", &files[0]]);
    assert_eq!(r.code, Some(7));
    assert!(r.err.contains("--projector"), "{}", r.err);
    // a projector that is none
    let r = embed(&["-m", &model, "--projector", bad.to_str().unwrap(), "x"]);
    assert_eq!(r.code, Some(7));
    assert!(r.err.contains("cannot load the projector"), "{}", r.err);
}

/// With a model file: `AILDB_TEST_MODEL=FILE cargo test -- --ignored`.
/// Texts that mean the same are nearer each other than texts that do
/// not, and the same text is the same vector on every run.
#[cfg(feature = "llama")]
#[test]
#[ignore = "needs a model file, named by AILDB_TEST_MODEL"]
fn a_model_file() {
    let model = std::env::var("AILDB_TEST_MODEL").expect("AILDB_TEST_MODEL names no model file");
    let texts = [
        "search_document: The cat sleeps on the warm windowsill.",
        "search_document: A kitten is napping in the sun by the window.",
        "search_document: The central bank raised interest rates by half a point.",
    ];
    let mut args = vec!["-m", model.as_str()];
    args.extend_from_slice(&texts);
    let r = embed(&args);
    assert_eq!(r.code, Some(0), "{}", r.err);
    let vectors: Vec<Vec<f64>> = r
        .out
        .lines()
        .map(|l| {
            let v: serde_json::Value = serde_json::from_str(l).unwrap();
            v["vector"]
                .as_array()
                .unwrap()
                .iter()
                .map(|x| x.as_f64().unwrap())
                .collect()
        })
        .collect();
    assert_eq!(vectors.len(), 3);
    let cosine = |a: &[f64], b: &[f64]| {
        let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let len = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
        dot / (len(a) * len(b))
    };
    let (near, far) = (
        cosine(&vectors[0], &vectors[1]),
        cosine(&vectors[0], &vectors[2]),
    );
    assert!(
        near > far + 0.1,
        "the cats {near}, the cat and the bank {far}"
    );
    let again = embed(&args);
    assert_eq!(again.out, r.out);
    // the processor asked for by its kind, and by a name in any case
    let name = aildb(&["devices".as_ref()]);
    let name: serde_json::Value = serde_json::from_str(
        name.out
            .lines()
            .find(|l| l.contains("\"kind\":\"cpu\""))
            .unwrap(),
    )
    .unwrap();
    let name = name["name"].as_str().unwrap().to_lowercase();
    for device in ["cpu", name.as_str()] {
        let mut with = vec!["--device", device];
        with.extend_from_slice(&args);
        let on = embed(&with);
        assert_eq!(on.code, Some(0), "{device}: {}", on.err);
        assert_eq!(on.out.lines().count(), 3);
    }
    // a text embedded alone is, nearly, what it is among others
    for (i, text) in texts.iter().enumerate() {
        let alone = embed(&["-m", model.as_str(), text]);
        let v: serde_json::Value = serde_json::from_str(alone.out.trim()).unwrap();
        let v: Vec<f64> = v["vector"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect();
        let same = cosine(&v, &vectors[i]);
        assert!(same > 0.9999, "the text {i} alone and among others {same}");
    }
    println!(
        "dimension {}, cats {near:.4}, cat and bank {far:.4}",
        vectors[0].len()
    );
}

/// With a model file: more texts than one run of the model takes, of
/// several lengths, each give a vector, and a text has the vector it
/// has alone, or one beside it: the context is made for the texts of
/// a call, and the model is the same in a context of any length.
#[cfg(feature = "llama")]
#[test]
#[ignore = "needs a model file, named by AILDB_TEST_MODEL"]
fn a_model_file_and_texts_of_many_runs() {
    let model = std::env::var("AILDB_TEST_MODEL").expect("AILDB_TEST_MODEL names no model file");
    let texts: Vec<String> = (0..70)
        .map(|i| {
            format!(
                "search_document: {}",
                "the pump of line 3 was stopped. ".repeat(1 + i % 9)
            )
        })
        .collect();
    let vectors = |texts: &[String]| -> Vec<Vec<f64>> {
        let mut args = vec!["-m", model.as_str()];
        args.extend(texts.iter().map(String::as_str));
        let r = embed(&args);
        assert_eq!(r.code, Some(0), "{}", r.err);
        r.out
            .lines()
            .map(|l| {
                let v: serde_json::Value = serde_json::from_str(l).unwrap();
                v["vector"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|x| x.as_f64().unwrap())
                    .collect()
            })
            .collect()
    };
    let all = vectors(&texts);
    assert_eq!(all.len(), texts.len());
    let cosine = |a: &[f64], b: &[f64]| {
        let dot: f64 = a.iter().zip(b).map(|(x, y)| x * y).sum();
        let len = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
        dot / (len(a) * len(b))
    };
    for i in [0, 8, 33, 69] {
        let alone = vectors(&texts[i..=i]);
        let near = cosine(&all[i], &alone[0]);
        assert!(
            near > 0.999,
            "the text {i} alone and with the others: {near}"
        );
    }
}
