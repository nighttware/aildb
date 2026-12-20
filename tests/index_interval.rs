//! The place of a record that is an interval of a recording or of a
//! video: what its fields give as the source of a result.

use aildb::format::bytes::put_f32s;
use aildb::format::record::{Record, Value};
use aildb::format::{Header, Measure};
use aildb::index::extract::{MEDIA, Modality};
use aildb::index::source::{self, Place, Source};
use aildb::store::{Index, NewSegment, Writer};
use serde_json::json;

/// The sources of these records, written to an index and read back.
fn sources(records: &[Record]) -> Vec<Option<Source>> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("i.aildb");
    let mut vectors = Vec::new();
    for _ in records {
        put_f32s(&mut vectors, &[1.0, 0.0]);
    }
    let mut w = Writer::create(&path, Header::new(2, Measure::Dot).unwrap()).unwrap();
    w.add(&NewSegment {
        vectors: &[&vectors],
        records,
        data: None,
        integers: false,
        groups: None,
    })
    .unwrap();
    w.publish().unwrap();
    let index = Index::open(&path).unwrap();
    let segment = &index.segments()[0];
    let read = index.records(segment).unwrap();
    (0..read.len())
        .map(|i| source::of(&read.get(i).unwrap()))
        .collect()
}

fn media(path: &str, language: &str, modality: &str, start: i64, end: i64) -> Record {
    Record::new(format!("{path}:{modality}:{start}-{end}"))
        .with("path", Value::Text(path.to_string()))
        .with("language", Value::Text(language.to_string()))
        .with("modality", Value::Text(modality.to_string()))
        .with("start_ms", Value::Integer(start))
        .with("end_ms", Value::Integer(end))
}

/// A record of what is said has its interval, the first millisecond
/// of it and the first that is not; one of a scene has the time of
/// its frame too. The object and the line say the same.
#[test]
fn the_interval_of_speech_and_of_a_scene() {
    let said = sources(&[
        media("talks/a.mp3", "mp3", "speech", 61_250, 75_000),
        media("b.mp4", "mp4", "visual", 3_600_000, 3_604_000)
            .with("frame_ms", Value::Integer(3_601_500)),
        media("b.mp4", "mp4", "speech", 0, 1),
    ]);
    let speech = said[0].clone().unwrap();
    assert_eq!(
        speech,
        Source {
            path: "talks/a.mp3".to_string(),
            format: "mp3",
            place: Place::Interval {
                modality: Modality::Speech,
                start_ms: 61_250,
                end_ms: 75_000,
                frame_ms: None,
            },
        }
    );
    assert_eq!(
        speech.json(),
        json!({"path": "talks/a.mp3", "format": "mp3", "modality": "speech",
               "start_ms": 61_250, "end_ms": 75_000})
    );
    assert_eq!(
        speech.line(),
        "talks/a.mp3 (mp3): speech from 1:01.250 to 1:15.000"
    );
    let scene = said[1].clone().unwrap();
    assert_eq!(
        scene.json(),
        json!({"path": "b.mp4", "format": "mp4", "modality": "visual",
               "start_ms": 3_600_000, "end_ms": 3_604_000, "frame_ms": 3_601_500})
    );
    assert_eq!(
        scene.line(),
        "b.mp4 (mp4): a scene from 1:00:00.000 to 1:00:04.000, its frame at 1:00:01.500"
    );
    assert_eq!(
        said[2].clone().unwrap().line(),
        "b.mp4 (mp4): speech from 0:00.000 to 0:00.001"
    );
    // the object is in the order a result gives it
    assert_eq!(
        speech.json().to_string(),
        r#"{"path":"talks/a.mp3","format":"mp3","modality":"speech","start_ms":61250,"end_ms":75000}"#
    );
}

/// Every format of a recording and of a video is said as it is
/// named, and a record whose fields are not those of an interval has
/// no source: a modality that is none, a time that is missing or
/// below zero, an end before the start. A record that says a
/// modality and is of no such format is what its other fields say.
#[test]
fn what_is_an_interval_and_what_is_not() {
    let all: Vec<Record> = MEDIA
        .iter()
        .map(|format| media("a", format, "speech", 0, 10))
        .collect();
    for (said, format) in sources(&all).iter().zip(MEDIA) {
        assert_eq!(said.as_ref().unwrap().format, format);
    }
    let none = sources(&[
        media("a.wav", "wav", "smell", 0, 10),
        media("a.wav", "wav", "speech", -1, 10),
        media("a.wav", "wav", "speech", 10, 9),
        Record::new("a.wav")
            .with("path", Value::Text("a.wav".to_string()))
            .with("language", Value::Text("wav".to_string()))
            .with("modality", Value::Text("speech".to_string()))
            .with("start_ms", Value::Integer(0)),
    ]);
    assert_eq!(none, [None, None, None, None]);
    let text = sources(&[media("a.rs", "rust", "speech", 0, 10)
        .with("start", Value::Integer(4))
        .with("end", Value::Integer(9))]);
    assert_eq!(
        text[0].clone().unwrap().place,
        Place::Lines { start: 4, end: 9 }
    );
    // an interval of no length is one, the only one whose end is
    // of it: a frame alone, which is shown at a time and for none
    // that the file says
    let frame = |start, end, at| {
        media("a.mp4", "mp4", "visual", start, end).with("frame_ms", Value::Integer(at))
    };
    let empty = sources(&[
        media("a.mp4", "mp4", "visual", 500, 500),
        frame(500, 500, 500),
    ]);
    assert!(matches!(
        empty[0].clone().unwrap().place,
        Place::Interval {
            start_ms: 500,
            end_ms: 500,
            frame_ms: None,
            ..
        }
    ));
    assert!(matches!(
        empty[1].clone().unwrap().place,
        Place::Interval {
            frame_ms: Some(500),
            ..
        }
    ));
    // the frame of a scene is of the scene: from its start and
    // before its end
    let of_it = sources(&[frame(500, 900, 500), frame(500, 900, 899)]);
    assert!(of_it.iter().all(Option::is_some));
    let of_another = sources(&[
        frame(500, 900, 499),
        frame(500, 900, 900),
        frame(500, 900, 4000),
        frame(500, 500, 501),
    ]);
    assert_eq!(of_another, [None, None, None, None]);
}
