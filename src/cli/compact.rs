//! `aildb compact FILE [--compress]`.

use std::io::Write;
use std::path::Path;

use serde_json::json;

use aildb::error::Result;

pub fn run(file: &Path, compress: bool, out: &mut dyn Write) -> Result<()> {
    let done = match compress {
        true => aildb::store::compress(file)?,
        false => aildb::store::compact(file)?,
    };
    super::line(
        out,
        &json!({
            "records": done.records,
            "bytes_before": done.bytes_before,
            "bytes_after": done.bytes_after,
        }),
    )
}
