//! `aildb check FILE`.

use std::io::Write;
use std::path::Path;

use serde_json::{Map, json};

use aildb::error::Result;
use aildb::store::Index;

pub fn run(file: &Path, out: &mut dyn Write) -> Result<()> {
    let report = Index::open(file)?.verify()?;
    let sections: Map<String, serde_json::Value> = report
        .sections
        .iter()
        .map(|(name, len)| (name.clone(), json!(len)))
        .collect();
    super::line(
        out,
        &json!({
            "version": report.version,
            "dimension": report.dimension,
            "measure": report.measure,
            "records": report.records,
            "removed": report.removed,
            "segments": report.segments,
            "groups": report.groups,
            "int8": report.integers,
            "sequence": report.sequence,
            "bytes": report.bytes,
            "tail": report.tail,
            "sections": sections,
            "attachments": report.attachments,
            "attached": report.attached,
            "stored": report.stored,
            "detached": report.detached,
        }),
    )
}
