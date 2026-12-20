//! `aildb embed`.

use std::io::{BufRead, Write};

use aildb::embed::{Kind, Options, open};
use aildb::error::{Error, Result};

pub struct Args<'a> {
    pub model: &'a str,
    pub prefix: &'a str,
    pub query: bool,
    pub options: Options,
    pub images: &'a [std::path::PathBuf],
    pub texts: &'a [String],
}

pub fn run(args: &Args, out: &mut dyn Write) -> Result<()> {
    let mut texts: Vec<String> = args.texts.to_vec();
    if texts.is_empty() && args.images.is_empty() {
        for line in std::io::stdin().lock().lines() {
            texts.push(line.map_err(|e| match e.kind() {
                std::io::ErrorKind::InvalidData => {
                    Error::invalid("a text of the standard input is not UTF-8")
                }
                _ => Error::io("cannot read the texts from the standard input", e),
            })?);
        }
    }
    let texts: Vec<String> = texts
        .iter()
        .map(|t| format!("{}{t}", args.prefix))
        .collect();
    // an image that cannot be read is said before a model is loaded
    let mut images = Vec::with_capacity(args.images.len());
    for file in args.images {
        images.push(
            std::fs::read(file)
                .map_err(|e| Error::io(format!("cannot read {}", file.display()), e))?,
        );
    }
    let mut engine = open(args.model, &args.options)?;
    let kind = match args.query {
        true => Kind::Query,
        false => Kind::Document,
    };
    // a few texts at a time: a line is printed when its text is
    // embedded, and nothing is held for long
    for some in texts.chunks(16) {
        let refs: Vec<&str> = some.iter().map(String::as_str).collect();
        for vector in engine.embed(&refs, kind)? {
            let numbers: Vec<String> = vector.iter().map(f32::to_string).collect();
            writeln!(out, "{{\"vector\":[{}]}}", numbers.join(","))
                .map_err(|e| Error::io("cannot write the output", e))?;
        }
    }
    // the images after the texts, each a line when it is embedded
    for (image, file) in images.iter().zip(args.images) {
        // an image that the engine cannot read is said by its file
        let vectors = engine.embed_images(&[image]).map_err(|e| match e {
            Error::Image(why) => Error::Image(format!("{}: {why}", file.display())),
            other => other,
        })?;
        for vector in vectors {
            let numbers: Vec<String> = vector.iter().map(f32::to_string).collect();
            writeln!(out, "{{\"vector\":[{}]}}", numbers.join(","))
                .map_err(|e| Error::io("cannot write the output", e))?;
        }
    }
    Ok(())
}

/// `aildb devices`: a line for each device of the engine.
pub fn devices(out: &mut dyn Write) -> Result<()> {
    for d in aildb::embed::devices()? {
        super::line(
            out,
            &serde_json::json!({
                "name": d.name,
                "kind": d.kind,
                "backend": d.backend,
                "description": d.description,
                "memory": d.memory,
                "memory_free": d.memory_free,
            }),
        )?;
    }
    Ok(())
}
