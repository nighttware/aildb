//! The file of an index on a disk: read through a mapping, appended to
//! by one writer at a time, written again by a compaction.

pub mod compact;
mod compressed;
pub mod found;
pub mod identity;
pub mod payload;
pub mod reader;
pub mod scratch;
pub mod writer;

pub use compact::{Compacted, compact, compact_as, compact_held, compress};
pub use found::Found;
pub use payload::{AttachmentReader, Payload, Pieces};
pub use reader::{Index, Report, Segment};
pub use scratch::{Numbers, Scratch};
pub use writer::{Items, NewSegment, Ordered, Part, Parts, Runs, Sink, Writer};
