//! `aildb index DIRECTORY` and `aildb index -r REPOSITORY`.

use std::io::Write;
use std::path::Path;

use serde_json::json;

use aildb::error::Result;
use aildb::index::repository::run_repository;
use aildb::index::{Options, Summary, run as index};

pub fn run(dir: &Path, options: &Options, out: &mut dyn Write) -> Result<()> {
    let s = index(dir, options, &mut |_| {})?;
    super::line(out, &said(&s))
}

/// The same line, with the repository, its commit and the file of the
/// index.
pub fn repository(
    from: &str,
    output: Option<&Path>,
    options: &Options,
    out: &mut dyn Write,
) -> Result<()> {
    let done = run_repository(from, output, options, &mut |_| {})?;
    let mut line = said(&done.summary);
    line["repository"] = json!(done.origin.url);
    line["commit"] = json!(done.origin.commit);
    line["file"] = json!(done.file.to_string_lossy());
    super::line(out, &line)
}

fn said(s: &Summary) -> serde_json::Value {
    let partial: Vec<_> = s
        .partial
        .iter()
        .map(|p| json!({"path": p.path, "pages": p.pages}))
        .collect();
    let skipped: Vec<_> = s
        .skipped
        .iter()
        .map(|f| json!({"path": f.path, "reason": f.reason}))
        .collect();
    let incomplete: Vec<_> = s
        .incomplete
        .iter()
        .map(|f| json!({"path": f.path, "track": f.track, "reason": f.reason}))
        .collect();
    json!({
            "files": s.files,
            "records": s.records,
            "added": s.added,
            "changed": s.changed,
            "removed": s.removed,
            "unchanged": s.unchanged,
            "embedded": s.embedded,
            "passed_over": s.passed_over,
            "rebuilt": s.rebuilt,
            "compacted": s.compacted,
            "git": s.git,
            "bytes": s.bytes,
            "originals": s.originals,
            "images_skipped": s.images_skipped,
            "speech_skipped": s.speech_skipped,
            "transcribed_ms": s.transcribed_ms,
            "partial": partial,
            "skipped": skipped,
            "incomplete": incomplete,
    })
}
