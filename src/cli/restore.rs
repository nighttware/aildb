//! `aildb restore FILE -o DIRECTORY`.

use std::io::Write;
use std::path::Path;

use serde_json::json;

use aildb::error::Result;
use aildb::index::index_path;
use aildb::index::restore::restore;
use aildb::store::Index;

pub fn run(file: &Path, output: &Path, out: &mut dyn Write) -> Result<()> {
    let index = match file.is_dir() {
        true => Index::open(&index_path(file))?,
        false => Index::open(file)?,
    };
    let done = restore(&index, output)?;
    let missing: Vec<_> = done
        .missing
        .iter()
        .map(|(path, why)| json!({"path": path, "reason": why.to_string()}))
        .collect();
    super::line(
        out,
        &json!({"files": done.files, "bytes": done.bytes, "missing": missing}),
    )
}
