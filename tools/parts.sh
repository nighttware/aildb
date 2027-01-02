#!/bin/sh
# tools/parts.sh INDEX -- what the bytes of an index are, and what its
# data would be if they were compressed: make parts INDEX=FILE.
#
# INDEX is the file of an index or a directory that was indexed.
# examples/parts.rs prints the bytes of each kind of part, every other
# byte of the file by what it is, and the originals by their kind and
# how many bytes of them are of distinct contents, and writes
# the data of the records to build/parts/data; that file is then
# compressed whole by gzip -9 and, where they are installed, by
# zstd -19 and xz -9, and the bytes of each result are printed. A part
# that a search reads a record of could not be compressed as one
# piece, so these are the most that a compression of the data saves.
set -eu

[ $# -eq 1 ] || { echo "usage: tools/parts.sh INDEX" >&2; exit 2; }
index=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
top=$(cd "$(dirname "$0")/.." && pwd)
cd "$top"
bin=${CARGO_TARGET_DIR:-target}/release

cargo build --release --example parts
mkdir -p build/parts
"$bin/examples/parts" "$index" build/parts/data
echo "data of the records, gzip -9 $(gzip -9 -c build/parts/data | wc -c)"
if command -v zstd >/dev/null 2>&1; then
	echo "data of the records, zstd -19 $(zstd -19 -q -c build/parts/data | wc -c)"
fi
if command -v xz >/dev/null 2>&1; then
	echo "data of the records, xz -9 $(xz -9 -c build/parts/data | wc -c)"
fi
