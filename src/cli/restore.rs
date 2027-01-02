//! `aildb restore FILE -o DIRECTORY`.

use std::io::Write;
use std::path::Path;

use serde_json::json;

use aildb::error::{Error, Result};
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
    // the files are there, whatever becomes of the line: the command
    // again would find a directory that is not empty
    super::line(
        out,
        &json!({"files": done.files, "bytes": done.bytes, "missing": missing}),
    )
    .map_err(|e| match e {
        Error::Io(what, why) => Error::Io(
            format!("every file is in {}, but {what}", output.display()),
            why,
        ),
        other => other,
    })
}
