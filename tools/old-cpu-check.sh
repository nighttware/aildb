#!/bin/sh
# tools/old-cpu-check.sh [EXECUTABLE] -- aildb on a processor without
# AVX: make old-cpu-check.
#
# qemu-x86_64, the one of the user mode of QEMU, named by QEMU if it is
# not in the path, runs the executable on a Nehalem of 2008. What build
# writes there and what search prints, for each measure, exactly and
# with --recall, are compared with those of this processor; and
# `aildb devices` starts the engine of the models, or says that it
# cannot and ends with 7, and is not ended by the system. With
# MODEL=FILE a text is embedded there too, by an executable whose
# engine was compiled without AVX (docs/install.md).
set -eu

top=$(cd "$(dirname "$0")/.." && pwd)
cd "$top"
qemu=${QEMU:-qemu-x86_64}
command -v "$qemu" >/dev/null || { echo "old-cpu-check: no $qemu" >&2; exit 2; }
if [ $# -eq 0 ]; then
	cargo build --release
	set -- "${CARGO_TARGET_DIR:-$(cargo metadata --no-deps --format-version 1 |
		sed 's/.*"target_directory":"\([^"]*\)".*/\1/')}/release/aildb"
fi
aildb=$1
old() { "$qemu" -cpu Nehalem "$aildb" "$@"; }
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT

# 3,000 records of 100 numbers, the same in each run
awk 'BEGIN { srand(1); for (n = 0; n < 3000; n++) {
	printf "{\"name\":\"%d\",\"vector\":[", n
	for (i = 0; i < 100; i++) printf "%s%.6f", i ? "," : "", rand() * 2 - 1
	print "]}" } }' >"$dir/records.jsonl"
query=$(awk 'BEGIN { srand(2); for (i = 0; i < 100; i++) printf "%s%.6f", i ? "," : "", rand() * 2 - 1 }')
for measure in cosine dot l2; do
	"$aildb" build "$dir/here" -r "$dir/records.jsonl" -m $measure --int8 -g >/dev/null
	old build "$dir/there" -r "$dir/records.jsonl" -m $measure --int8 -g >/dev/null
	cmp "$dir/here" "$dir/there"
	for recall in "" "-r 0.95"; do
		# shellcheck disable=SC2086
		"$aildb" search "$dir/here" --values="$query" $recall >"$dir/said-here"
		# shellcheck disable=SC2086
		old search "$dir/here" --values="$query" $recall >"$dir/said-there"
		[ "$(wc -l <"$dir/said-here")" -eq 10 ]
		cmp "$dir/said-here" "$dir/said-there"
	done
	echo "$measure: the same file and the same results"
done
status=0
old devices >"$dir/devices" 2>&1 || status=$?
case $status in
0) echo "the engine of the models starts" ;;
7) sed 's/^aildb: //' "$dir/devices" ;;
*) echo "old-cpu-check: aildb devices ended with $status" >&2; exit 1 ;;
esac
if [ -n "${MODEL:-}" ]; then
	mkdir "$dir/docs"
	echo "a cat sleeps on the roof" >"$dir/docs/a.md"
	old index -m "$MODEL" --device cpu "$dir/docs" >/dev/null
	old search "$dir/docs" --text "where is the cat" --device cpu | grep -q a.md
	echo "a text is embedded and found"
fi
