//! `build`: records and their vectors, given as files, written as a
//! new index (`docs/usage.md`).

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::Path;

use serde_json::Value as Json;

use crate::error::{Error, Result};
use crate::format::bytes::{f32s, put_f32s, u64_at};
use crate::format::record::{Record, Value, encode_keys, put_record, rekey};
use crate::format::rows::Rows;
use crate::format::{Header, MAX_DIMENSION, MAX_KEYS, Measure};
use crate::search::groups::{arrange, default_count};
use crate::search::score::normalize;
use crate::store::scratch::{Bytes, Scratch};
use crate::store::writer::{beside, lock};
use crate::store::{Items, Ordered, Part, Parts, Runs, Sink, Writer};

pub struct Input<'a> {
    /// The records, one object of JSON a line.
    pub records: &'a Path,
    /// The vectors as binary32, if the records do not have them.
    pub vectors: Option<&'a Path>,
    /// The dimension, if it is not that of the first record.
    pub dimension: Option<u32>,
    pub measure: Measure,
    /// Whether the vectors are written as integers of 8 bits too.
    pub integers: bool,
    /// Whether the records are put in groups, and in how many; 0 is
    /// the square root of their number.
    pub groups: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Built {
    pub records: u64,
    pub dimension: u32,
    pub bytes: u64,
}

fn at_line(n: usize, text: impl std::fmt::Display) -> Error {
    Error::invalid(format!("line {n} of the records: {text}"))
}

/// A record, its vector if the line has one, and its data.
type Line = (Record, Option<Vec<f32>>, Option<String>);

fn parse(n: usize, line: &str) -> Result<Line> {
    let json: Json =
        serde_json::from_str(line).map_err(|e| at_line(n, format!("not JSON, {e}")))?;
    let Json::Object(mut object) = json else {
        return Err(at_line(n, "not an object"));
    };
    let name = match object.remove("name") {
        Some(Json::String(s)) => s,
        Some(_) => return Err(at_line(n, "\"name\" is not a string")),
        None => return Err(at_line(n, "no \"name\"")),
    };
    let mut record = Record::new(name);
    match object.remove("fields") {
        None => {}
        Some(Json::Object(fields)) => {
            for (key, v) in fields {
                let value = match v {
                    Json::String(s) => Value::Text(s),
                    Json::Number(x) => match (x.as_i64(), x.as_f64()) {
                        (Some(i), _) => Value::Integer(i),
                        (None, Some(f)) if f.is_finite() && !x.is_u64() => Value::Real(f),
                        _ => {
                            return Err(at_line(
                                n,
                                format!("the number of the field {key:?} is too large"),
                            ));
                        }
                    },
                    _ => {
                        return Err(at_line(
                            n,
                            format!("the field {key:?} is neither a string nor a number"),
                        ));
                    }
                };
                record.fields.insert(key, value);
            }
        }
        Some(_) => return Err(at_line(n, "\"fields\" is not an object")),
    }
    let vector = match object.remove("vector") {
        None => None,
        Some(Json::Array(a)) => {
            let mut v = Vec::with_capacity(a.len());
            for x in a {
                // a number that binary32 cannot hold becomes an
                // infinity, which is refused where vectors are checked
                let x = x
                    .as_f64()
                    .ok_or_else(|| at_line(n, "an element of \"vector\" is not a number"))?;
                v.push(x as f32);
            }
            Some(v)
        }
        Some(_) => return Err(at_line(n, "\"vector\" is not an array")),
    };
    let data = match object.remove("data") {
        None => None,
        Some(Json::String(s)) => Some(s),
        Some(_) => return Err(at_line(n, "\"data\" is not a string")),
    };
    if let Some(key) = object.keys().next() {
        return Err(at_line(n, format!("{key:?} is no member of a record")));
    }
    record.validate().map_err(|e| at_line(n, e))?;
    Ok((record, vector, data))
}

/// The vectors of a build, four bytes an element, where they are read
/// from. None of them is in the memory of the process.
enum Held {
    /// An index of no records.
    Nothing,
    /// The file of the vectors, mapped to be read.
    Given(memmap2::Mmap),
    /// A file of this build beside the index.
    Kept(Bytes),
}

impl Held {
    fn bytes(&self) -> &[u8] {
        match self {
            Held::Nothing => &[],
            Held::Given(m) => m,
            Held::Kept(b) => b,
        }
    }
}

/// The vectors of the file `path`, mapped; nothing for a file of no
/// bytes.
fn raw_vectors(path: &Path) -> Result<Option<memmap2::Mmap>> {
    let name = path.display();
    let file = File::open(path).map_err(|e| Error::io(format!("cannot open {name}"), e))?;
    let len = file
        .metadata()
        .map_err(|e| Error::io(format!("cannot read {name}"), e))?
        .len();
    if len % 4 != 0 {
        return Err(Error::invalid(format!(
            "the {len} bytes of the vectors are no multiple of 4"
        )));
    }
    if len == 0 {
        return Ok(None);
    }
    // SAFETY: the mapping is read-only. A program that changes the
    // file while it is read can make the vectors of the index other
    // than the ones that were checked, which `check` then says of the
    // index.
    let map = unsafe { memmap2::Mmap::map(&file) };
    map.map(Some)
        .map_err(|e| Error::io(format!("cannot map {name}"), e))
}

fn refuse(i: usize, e: Error) -> Error {
    Error::invalid(format!("record {}: {e}", i + 1))
}

/// The vector in `row` divided by its length, as bytes in `bytes`.
fn unit(i: usize, row: &[u8], one: &mut Vec<f32>, bytes: &mut Vec<u8>) -> Result<()> {
    one.clear();
    one.extend(f32s(row));
    normalize(one).map_err(|e| refuse(i, e))?;
    bytes.clear();
    put_f32s(bytes, one);
    Ok(())
}

/// The vectors of a file, rows of `width` bytes, each divided by its
/// length as it is fed: what the cosine stores of them, with no copy
/// of them kept. Every feed divides them again, and gives the same
/// bytes.
struct Units<'a> {
    rows: &'a [u8],
    width: usize,
}

impl Part for Units<'_> {
    fn feed(&self, to: &mut Sink) -> Result<()> {
        let (mut one, mut bytes) = (Vec::new(), Vec::new());
        let mut piece = Vec::with_capacity(PIECE + self.width);
        for (i, row) in self.rows.chunks_exact(self.width).enumerate() {
            unit(i, row, &mut one, &mut bytes)?;
            piece.extend_from_slice(&bytes);
            if piece.len() >= PIECE {
                to(&piece)?;
                piece.clear();
            }
        }
        match piece.is_empty() {
            true => Ok(()),
            false => to(&piece),
        }
    }
}

/// The bytes of a piece that `Units` feeds.
const PIECE: usize = 1 << 20;

/// The vectors of `map`, rows of `width` bytes, with the length 1:
/// `map` itself if every one has it as it is given, and otherwise a
/// copy of them in the file `<beside>.vectors`.
fn units(map: memmap2::Mmap, width: usize, beside: &Path) -> Result<Held> {
    let (mut one, mut bytes) = (Vec::new(), Vec::new());
    let mut first = None;
    for (i, row) in map.chunks_exact(width).enumerate() {
        unit(i, row, &mut one, &mut bytes)?;
        if row != &bytes[..] {
            first = Some(i);
            break;
        }
    }
    let Some(first) = first else {
        return Ok(Held::Given(map));
    };
    let kept = Scratch::create(beside, "vectors")?;
    let mut out = BufWriter::with_capacity(1 << 20, kept.file());
    out.write_all(&map[..first * width])
        .map_err(|e| kept.error(e))?;
    for (i, row) in map.chunks_exact(width).enumerate().skip(first) {
        unit(i, row, &mut one, &mut bytes)?;
        out.write_all(&bytes).map_err(|e| kept.error(e))?;
    }
    out.flush().map_err(|e| kept.error(e))?;
    drop(out);
    Ok(Held::Kept(kept.read()?))
}

/// The index `out` written from `input`, in the place of what was
/// there.
///
/// Nothing of a record stays in memory: as the records are read, the
/// name and the fields of each, its data and its vector are written
/// to scratch files beside the index, `<out>.tmp.records`, `.data`,
/// `.ends` and `.vectors` with two numbers after each, which are
/// mapped when the index is written from them and gone when the build
/// ends
/// (`docs/durability.md`, "A new file"). What is held is the keys of
/// the records and, with groups, their means.
pub fn build(out: &Path, input: &Input) -> Result<Built> {
    let name = input.records.display();
    let file =
        File::open(input.records).map_err(|e| Error::io(format!("cannot open {name}"), e))?;
    // the lock before the first of those files is made: they are this
    // writer's alone
    let held = lock(out)?;
    let tmp = beside(out, ".tmp");
    let kept_fields = Scratch::create(&tmp, "records")?;
    let kept_data = Scratch::create(&tmp, "data")?;
    let kept_ends = Scratch::create(&tmp, "ends")?;
    let kept_vectors = match input.vectors {
        Some(_) => None,
        None => Some(Scratch::create(&tmp, "vectors")?),
    };
    // the number that a key is written with until all keys are known:
    // its place among the keys as they were first seen
    let mut seen: HashMap<String, u16> = HashMap::new();
    let mut dimension = input.dimension.map(|d| d as usize);
    let mut count = 0usize;
    let mut keeps = false;
    {
        let mut fields = BufWriter::with_capacity(1 << 20, kept_fields.file());
        let mut data = BufWriter::with_capacity(1 << 20, kept_data.file());
        let mut ends = BufWriter::with_capacity(1 << 16, kept_ends.file());
        let mut vectors = kept_vectors
            .as_ref()
            .map(|s| BufWriter::with_capacity(1 << 20, s.file()));
        let vectors_error = |e| Error::io("cannot write the vectors beside the index", e);
        let (mut fields_end, mut data_end) = (0u64, 0u64);
        let (mut one, mut bytes) = (Vec::new(), Vec::new());
        for (i, line) in BufReader::new(file).lines().enumerate() {
            let n = i + 1;
            let line = line.map_err(|e| match e.kind() {
                std::io::ErrorKind::InvalidData => at_line(n, "not UTF-8"),
                _ => Error::io(format!("cannot read {name}"), e),
            })?;
            let (record, vector, text) = parse(n, &line)?;
            match (vector, &mut vectors) {
                (Some(_), None) => {
                    return Err(at_line(
                        n,
                        "a \"vector\", when the vectors are given as a file",
                    ));
                }
                (None, Some(_)) => return Err(at_line(n, "no \"vector\"")),
                (Some(mut v), Some(to)) => {
                    let d = *dimension.get_or_insert(v.len());
                    if v.len() != d {
                        return Err(at_line(
                            n,
                            format!("a vector of {} elements, not {d}", v.len()),
                        ));
                    }
                    match input.measure {
                        Measure::Cosine => normalize(&mut v).map_err(|e| refuse(i, e))?,
                        Measure::L2 | Measure::Dot => {
                            if v.iter().any(|x| !x.is_finite()) {
                                let e =
                                    Error::invalid("a vector has an element that is not finite");
                                return Err(refuse(i, e));
                            }
                        }
                    }
                    bytes.clear();
                    put_f32s(&mut bytes, &v);
                    to.write_all(&bytes).map_err(vectors_error)?;
                }
                (None, None) => {}
            }
            for key in record.fields.keys() {
                if !seen.contains_key(key) {
                    if seen.len() >= MAX_KEYS {
                        return Err(Error::invalid(format!(
                            "the records have more than {MAX_KEYS} keys"
                        )));
                    }
                    seen.insert(key.clone(), seen.len() as u16);
                }
            }
            one.clear();
            // every key of the record was just put among them
            put_record(&mut one, &record, &|k| seen.get(k).copied().unwrap_or(0));
            fields.write_all(&one).map_err(|e| kept_fields.error(e))?;
            fields_end += one.len() as u64;
            if let Some(text) = &text {
                keeps = true;
                data.write_all(text.as_bytes())
                    .map_err(|e| kept_data.error(e))?;
                data_end += text.len() as u64;
            }
            ends.write_all(&fields_end.to_le_bytes())
                .and_then(|()| ends.write_all(&data_end.to_le_bytes()))
                .map_err(|e| kept_ends.error(e))?;
            count += 1;
        }
        fields.flush().map_err(|e| kept_fields.error(e))?;
        data.flush().map_err(|e| kept_data.error(e))?;
        ends.flush().map_err(|e| kept_ends.error(e))?;
        if let Some(to) = &mut vectors {
            to.flush().map_err(vectors_error)?;
        }
    }
    // whether the vectors are divided by their lengths as they are fed
    let mut divided = false;
    let vectors = match (input.vectors, kept_vectors) {
        (Some(path), _) => {
            let d = dimension.ok_or_else(|| {
                Error::Usage("vectors that are given as a file need the dimension".into())
            })?;
            let map = raw_vectors(path)?;
            let elements = map.as_ref().map_or(0, |m| m.len() / 4);
            if d == 0 || elements != count * d {
                return Err(Error::invalid(format!(
                    "{elements} elements of vectors are not {count} vectors of the dimension {d}"
                )));
            }
            match (map, input.measure) {
                (None, _) => Held::Nothing,
                // the groups are made of the vectors as they are
                // stored, read in any order: a copy with the length 1,
                // unless they have it where they are, on the disk
                (Some(map), Measure::Cosine) if input.groups.is_some() => units(map, d * 4, &tmp)?,
                // without groups they are divided as they are written
                (Some(map), Measure::Cosine) => {
                    divided = true;
                    Held::Given(map)
                }
                (Some(map), Measure::L2 | Measure::Dot) => {
                    for (i, row) in map.chunks_exact(d * 4).enumerate() {
                        if f32s(row).any(|x| !x.is_finite()) {
                            let e = Error::invalid("a vector has an element that is not finite");
                            return Err(refuse(i, e));
                        }
                    }
                    Held::Given(map)
                }
            }
        }
        (None, Some(kept)) => Held::Kept(kept.read()?),
        (None, None) => Held::Nothing,
    };
    let Some(d) = dimension else {
        return Err(Error::invalid(
            "an index of no records needs the dimension to be given",
        ));
    };
    let header = Header::new(u32::try_from(d).unwrap_or(MAX_DIMENSION + 1), input.measure)?;

    // the keys in their order, and the number each has in the segment
    let mut keys: Vec<&str> = seen.keys().map(String::as_str).collect();
    keys.sort_unstable();
    let before = encode_keys(&keys)?;
    let mut places = vec![0u16; keys.len()];
    for (place, key) in keys.iter().enumerate() {
        places[seen[*key] as usize] = place as u16;
    }
    let same = places.iter().enumerate().all(|(a, b)| a == *b as usize);

    let (fields, data, ends) = (kept_fields.read()?, kept_data.read()?, kept_ends.read()?);
    // where the fields (0) and the data (1) of the record `i` end
    let end = |i: usize, which: usize| match i {
        0 => 0,
        _ => u64_at(&ends, (i - 1) * 16 + which * 8) as usize,
    };
    let all = vectors.bytes();
    let rows = Rows::whole(d * 4, all);
    let arranged = match (input.groups, count > 0) {
        (Some(want), true) => {
            let want = match want {
                0 => default_count(count),
                n => n,
            };
            // the vectors stay where they are, and the segment is
            // written from them in the order of the groups
            Some(arrange(&rows, d, want, input.measure, Some(&tmp))?)
        }
        _ => None,
    };
    // the records in the order they are written
    let each = |f: &mut dyn FnMut(usize) -> Result<()>| -> Result<()> {
        match &arranged {
            None => (0..count).try_for_each(f),
            Some(a) => a.order.iter().try_for_each(|i| f(i as usize)),
        }
    };
    let changed = || Error::invalid("a file of the build was changed while it was read");
    let each_fields = |to: &mut Sink| {
        let mut again = Vec::new();
        each(&mut |i| {
            let bytes = fields.get(end(i, 0)..end(i + 1, 0)).ok_or_else(changed)?;
            match same {
                true => to(bytes),
                false => {
                    again.clear();
                    rekey(bytes, &places, &mut again)?;
                    to(&again)
                }
            }
        })
    };
    let each_data = |to: &mut Sink| {
        each(&mut |i| to(data.get(end(i, 1)..end(i + 1, 1)).ok_or_else(changed)?))
    };
    let fields_part = Items {
        before: &before,
        each: &each_fields,
    };
    let data_part = Items {
        before: &[],
        each: &each_data,
    };
    let runs = [all];
    let as_they_are = Runs(&runs);
    let with_length_1 = Units {
        rows: all,
        width: d * 4,
    };
    let in_groups = arranged.as_ref().map(|a| Ordered {
        rows: &rows,
        order: &a.order,
    });
    let mut writer = Writer::create_held(out, header, held)?;
    if count > 0 {
        writer.add_parts(&Parts {
            records: count as u64,
            vectors: match (&in_groups, divided) {
                (Some(o), _) => o,
                (None, true) => &with_length_1,
                (None, false) => &as_they_are,
            },
            fields: &fields_part,
            data: keeps.then_some(&data_part as &dyn Part),
            integers: input.integers,
            groups: arranged.as_ref().map(|a| &a.part[..]),
        })?;
    }
    let len = writer.publish()?;
    Ok(Built {
        records: count as u64,
        dimension: header.dimension,
        bytes: len,
    })
}
