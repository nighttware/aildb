//! `aildb search DIRECTORY --image FILE`: searching an indexed
//! directory by a picture of PNG or of JPEG, with the engine of the
//! tests (`fake-embedder`) and with a real model of images (`ignore`).

mod common;

#[cfg(feature = "fake-embedder")]
mod fake_tests {
    use std::ffi::OsStr;
    use std::path::Path;

    use crate::common::{Ran, aildb, jpeg_begun, png_head, write};

    fn picture(head: Vec<u8>, words: &str) -> Vec<u8> {
        let mut bytes = head;
        bytes.extend_from_slice(format!(" {words} ").as_bytes());
        bytes
    }

    fn index_dir(dir: &Path, model: &str) -> Ran {
        aildb(&[
            "index".as_ref(),
            dir.as_os_str(),
            "-m".as_ref(),
            OsStr::new(model),
        ])
    }

    fn search_image(target: &Path, image: &Path, more: &[&str]) -> Ran {
        let mut args: Vec<&OsStr> = vec![
            "search".as_ref(),
            target.as_os_str(),
            "--image".as_ref(),
            image.as_os_str(),
        ];
        args.extend(more.iter().map(OsStr::new));
        aildb(&args)
    }

    #[test]
    fn a_picture_finds_similar_pictures_and_honours_filters_and_refresh() {
        let top = tempfile::tempdir().unwrap();
        let dir = top.path().join("catalog");
        std::fs::create_dir_all(dir.join("equipment/pump-x200")).unwrap();
        std::fs::create_dir_all(dir.join("equipment/valve-v10")).unwrap();
        std::fs::create_dir_all(dir.join("other")).unwrap();

        std::fs::write(
            dir.join("equipment/pump-x200/front.png"),
            picture(png_head(640, 480), "centrifugal pump steel flange blue"),
        )
        .unwrap();
        std::fs::write(
            dir.join("equipment/valve-v10/side.jpg"),
            picture(jpeg_begun(800, 600, 0xC0, 8), "brass gate valve wheel"),
        )
        .unwrap();
        std::fs::write(
            dir.join("other/poster.png"),
            picture(png_head(640, 480), "centrifugal pump steel flange poster"),
        )
        .unwrap();
        std::fs::write(dir.join("notes.txt"), b"warehouse inventory list\n").unwrap();

        let indexed = index_dir(&dir, "fake-images:64");
        assert_eq!(indexed.code, Some(0), "{}", indexed.err);

        // a similar PNG picture (different dimensions and wording)
        // finds the matching equipment when filtered to equipment/
        let query = write(
            top.path(),
            "user_pump.png",
            &picture(png_head(320, 240), "centrifugal pump steel flange"),
        );
        let r = search_image(&dir, &query, &["-f", "path^=equipment/", "-k", "2"]);
        assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
        let hits: Vec<serde_json::Value> = r
            .out
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect();
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0]["name"], "equipment/pump-x200/front.png");
        assert_eq!(hits[0]["source"]["format"], "png");
        assert_eq!(hits[0]["source"]["width"], 640);
        assert_eq!(hits[0]["source"]["height"], 480);

        // --min-score drops records below the threshold
        let strict = search_image(
            &dir,
            &query,
            &["-f", "path^=equipment/", "--min-score", "0.99"],
        );
        assert_eq!((strict.code, strict.err.as_str()), (Some(0), ""));
        assert_eq!(strict.out, "");

        // a similar JPEG finds the JPEG equipment picture
        let query_jpg = write(
            top.path(),
            "user_valve.jpg",
            &picture(jpeg_begun(400, 300, 0xC0, 8), "brass gate valve"),
        );
        let r = search_image(&dir, &query_jpg, &["-k", "1"]);
        assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
        let first: serde_json::Value = serde_json::from_str(r.out.trim()).unwrap();
        assert_eq!(first["name"], "equipment/valve-v10/side.jpg");
        assert_eq!(first["source"]["format"], "jpeg");

        // adding a new picture is invisible with --stale and found
        // once a search without --stale refreshes the index
        std::fs::write(
            dir.join("equipment/compressor.png"),
            picture(png_head(500, 500), "rotary screw compressor tank"),
        )
        .unwrap();
        let query_comp = write(
            top.path(),
            "user_comp.png",
            &picture(png_head(250, 250), "rotary screw compressor tank"),
        );
        let stale = search_image(&dir, &query_comp, &["--stale", "-k", "1"]);
        assert_eq!(stale.code, Some(0), "{}", stale.err);
        let first: serde_json::Value = serde_json::from_str(stale.out.trim()).unwrap();
        assert_ne!(first["name"], "equipment/compressor.png");

        let fresh = search_image(&dir, &query_comp, &["-k", "1"]);
        assert_eq!(fresh.code, Some(0), "{}", fresh.err);
        let first: serde_json::Value = serde_json::from_str(fresh.out.trim()).unwrap();
        assert_eq!(first["name"], "equipment/compressor.png");
    }

    #[test]
    fn bad_arguments_and_bad_pictures_end_with_their_statuses() {
        let top = tempfile::tempdir().unwrap();
        let dir = top.path().join("d");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("a.png"),
            picture(png_head(64, 64), "pump steel flange"),
        )
        .unwrap();
        assert_eq!(index_dir(&dir, "fake-images:32").code, Some(0));

        let valid = write(top.path(), "q.png", &picture(png_head(64, 64), "pump"));

        // the file of an index is searched as its directory is
        let file = search_image(&dir.join(".aildb"), &valid, &[]);
        assert_eq!(file.code, Some(0), "{}", file.err);
        assert_eq!(file.out, search_image(&dir, &valid, &[]).out);

        // a file that is no index -> not valid (status 3)
        let none = search_image(&dir.join("a.png"), &valid, &[]);
        assert_eq!(none.code, Some(3));
        assert_eq!(none.out, "");

        // conflicting query options -> usage error (status 2)
        let both = aildb(&[
            "search".as_ref(),
            dir.as_os_str(),
            "--image".as_ref(),
            valid.as_os_str(),
            "--text".as_ref(),
            "pump".as_ref(),
        ]);
        assert_eq!(both.code, Some(2));

        // missing image file -> IO error (status 4)
        let missing = search_image(&dir, &top.path().join("absent.png"), &[]);
        assert_eq!(missing.code, Some(4));
        assert_eq!(missing.out, "");

        // unreadable or non-picture file -> invalid image (status 3)
        let not_image = write(top.path(), "text.txt", b"just plain text");
        let r = search_image(&dir, &not_image, &[]);
        assert_eq!(r.code, Some(3));
        assert!(r.err.contains("text.txt"), "{}", r.err);

        let corrupt = write(
            top.path(),
            "corrupt.png",
            &picture(png_head(64, 64), "unreadable-picture"),
        );
        let r = search_image(&dir, &corrupt, &[]);
        assert_eq!(r.code, Some(3));
        assert!(r.err.contains("corrupt.png"), "{}", r.err);

        // unindexed directory -> invalid (status 3)
        let empty_dir = top.path().join("unindexed");
        std::fs::create_dir_all(&empty_dir).unwrap();
        let r = search_image(&empty_dir, &valid, &[]);
        assert_eq!(r.code, Some(3));

        // directory indexed without a projector -> embedding error (status 7)
        let text_dir = top.path().join("text_only");
        std::fs::create_dir_all(&text_dir).unwrap();
        std::fs::write(text_dir.join("a.txt"), b"hello world\n").unwrap();
        assert_eq!(index_dir(&text_dir, "fake:32").code, Some(0));
        let r = search_image(&text_dir, &valid, &[]);
        assert_eq!(r.code, Some(7));
        assert!(r.err.contains("--projector"), "{}", r.err);
    }
}

/// Real multimodal model test, run by hand via:
/// `make test-model MODEL=FILE PROJECTOR=FILE`
#[cfg(feature = "llama")]
#[test]
#[ignore]
fn a_model_of_images_searches_a_directory_by_picture() {
    let Some(model) = std::env::var_os("AILDB_TEST_MODEL") else {
        return;
    };
    let Some(projector) = std::env::var_os("AILDB_TEST_PROJECTOR") else {
        return;
    };
    let draw = |size: usize, colour: [u8; 3], shape: &str, shift: isize| -> Vec<u8> {
        let mut rgb = vec![240u8; size * size * 3];
        let half = size as isize / 2;
        let radius = size as isize / 4;
        for y in 0..size as isize {
            for x in 0..size as isize {
                let dx = x - (half + shift);
                let dy = y - (half + shift);
                let inside = match shape {
                    "circle" => dx * dx + dy * dy <= radius * radius,
                    "square" => dx.abs() <= radius && dy.abs() <= radius,
                    _ => dy >= -radius && dy <= radius && dx.abs() * 2 <= (dy + radius),
                };
                if inside {
                    let at = ((y as usize) * size + (x as usize)) * 3;
                    rgb[at..at + 3].copy_from_slice(&colour);
                }
            }
        }
        aildb::index::picture::written(size, size, &rgb)
    };
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("circle.png"),
        draw(128, [220, 30, 30], "circle", 0),
    )
    .unwrap();
    std::fs::write(
        dir.join("square.png"),
        draw(128, [30, 60, 220], "square", 0),
    )
    .unwrap();
    std::fs::write(
        dir.join("triangle.png"),
        draw(128, [30, 180, 50], "triangle", 0),
    )
    .unwrap();

    let indexed = common::aildb(&[
        "index".as_ref(),
        dir.as_os_str(),
        "-m".as_ref(),
        &model,
        "--projector".as_ref(),
        &projector,
    ]);
    assert_eq!(indexed.code, Some(0), "{}", indexed.err);

    // a shifted red circle (different image bytes) finds circle.png first
    let query = common::write(
        top.path(),
        "query.png",
        &draw(128, [215, 35, 35], "circle", 8),
    );
    let found = common::aildb(&[
        "search".as_ref(),
        dir.as_os_str(),
        "--image".as_ref(),
        query.as_os_str(),
        "--stale".as_ref(),
    ]);
    assert_eq!(found.code, Some(0), "{}", found.err);
    let hits: Vec<serde_json::Value> = found
        .out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(hits[0]["name"], "circle.png");
}
