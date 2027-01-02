#!/bin/sh
# tools/originals.sh DIRECTORY -- what it costs and saves to compress
# the files of a directory as an index keeps them: make originals
# DIR=DIRECTORY.
#
# examples/originals.rs attaches every file below DIRECTORY to indexes
# in build/originals/work, of both versions of the format and compacted,
# and prints their bytes and the times of what is done with them. They
# are written over by the next run. It needs no model and no network.
set -eu

[ $# -eq 1 ] || { echo "usage: tools/originals.sh DIRECTORY" >&2; exit 2; }
dir=$(cd "$1" && pwd)
top=$(cd "$(dirname "$0")/.." && pwd)
cd "$top"
echo "aildb $(git rev-parse HEAD 2>/dev/null || echo unknown), $(date +%F)"
exec cargo run --release --quiet --example originals -- "$dir" build/originals/work
