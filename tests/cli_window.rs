//! The scenes of a video in which a part of the picture changes,
//! from the command to a result: `aildb index` makes a record of
//! each window, and `aildb search --text` and the tool `search` of
//! `aildb mcp` say the same interval and the same time of its frame,
//! which is the frame that the library gives of the video then. The
//! engine is the one of the tests and the video is decoded, so the
//! file is compiled with the features `video` and `fake-embedder`.
#![cfg(all(feature = "video", feature = "fake-embedder"))]

mod common;

use std::ffi::OsStr;
use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use aildb::index::video::Video;
use common::{Ran, aildb_env};
use serde_json::{Value as Json, json};

/// `aildb ARGS`, where git finds no work tree above `top`.
fn aildb(top: &Path, args: &[&OsStr]) -> Ran {
    aildb_env(args, &[("GIT_CEILING_DIRECTORIES", top.to_str().unwrap())])
}

/// The results of the tool `search` of `aildb mcp -d DIR` for a
/// query.
fn served(top: &Path, dir: &Path, query: &str) -> Vec<Json> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_aildb"))
        .args(["mcp", "--stale", "-d"])
        .arg(dir)
        // what the machine of the test names is not the test's
        .env_remove("AILDB_DEVICE")
        .env("GIT_CEILING_DIRECTORIES", top)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = child.stdin.take().unwrap();
    for line in [
        json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}}),
        json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": "search", "arguments": {"query": query, "limit": 10}}}),
    ] {
        writeln!(to, "{line}").unwrap();
    }
    drop(to);
    let done = child.wait_with_output().unwrap();
    assert_eq!(done.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&done.stderr), "");
    let out = String::from_utf8(done.stdout).unwrap();
    let answer: Json = serde_json::from_str(out.lines().nth(1).unwrap()).unwrap();
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    answer["result"]["structuredContent"]["results"]
        .as_array()
        .unwrap()
        .clone()
}

#[test]
fn the_command_and_the_server_say_the_frame_of_a_window() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let video = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media/square.mp4");
    std::fs::copy(&video, dir.join("square.mp4")).unwrap();
    let made = aildb(
        top.path(),
        &[
            "index".as_ref(),
            dir.as_os_str(),
            "-m".as_ref(),
            "fake-images:512".as_ref(),
        ],
    );
    assert_eq!((made.err.as_str(), made.code), ("", Some(0)));
    let summary: Json = serde_json::from_str(&made.out).unwrap();
    assert_eq!(summary["records"], 2, "{summary}");

    let found = aildb(
        top.path(),
        &[
            "search".as_ref(),
            dir.as_os_str(),
            "--text".as_ref(),
            "blue".as_ref(),
            "--stale".as_ref(),
            "-k".as_ref(),
            "10".as_ref(),
        ],
    );
    assert_eq!((found.err.as_str(), found.code), ("", Some(0)));
    let of_command: Vec<Json> = found
        .out
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    let of_server = served(top.path(), &dir, "blue");
    assert_eq!((of_command.len(), of_server.len()), (2, 2));
    let wanted = [
        json!({"path": "square.mp4", "format": "mp4", "modality": "visual",
            "start_ms": 0, "end_ms": 3000, "frame_ms": 1000}),
        json!({"path": "square.mp4", "format": "mp4", "modality": "visual",
            "start_ms": 3000, "end_ms": 6000, "frame_ms": 3000}),
    ];
    for results in [&of_command, &of_server] {
        let mut sources: Vec<&Json> = results.iter().map(|r| &r["source"]).collect();
        sources.sort_by_key(|s| s["start_ms"].as_u64());
        assert_eq!(sources, [&wanted[0], &wanted[1]]);
    }
    for (a, b) in of_command.iter().zip(&of_server) {
        assert_eq!((&a["name"], &a["source"]), (&b["name"], &b["source"]));
    }

    // and the frame of that time is the one in which the square is
    // of the other colour
    let middle = |time_ms: u64| {
        let frame = Video::open(&video, "mp4").unwrap().next(time_ms).unwrap();
        assert_eq!(frame.time_ms, time_ms);
        let rgb = frame.rgb();
        let at = (frame.height / 2 * frame.width + frame.width / 2) * 3;
        (rgb[at] > 180, rgb[at + 2] > 180)
    };
    assert_eq!(middle(1000), (true, false));
    assert_eq!(middle(3000), (false, true));
}
