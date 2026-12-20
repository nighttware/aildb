//! `aildb index DIRECTORY`.

use std::io::Write;
use std::path::Path;

use serde_json::json;

use aildb::error::Result;
use aildb::index::{Options, run as index};

pub fn run(dir: &Path, options: &Options, out: &mut dyn Write) -> Result<()> {
    let s = index(dir, options, &mut |_| {})?;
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
    super::line(
        out,
        &json!({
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
        }),
    )
}
