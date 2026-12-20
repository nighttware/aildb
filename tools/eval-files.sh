#!/bin/sh
# tools/eval-files.sh MODEL PROJECTOR -- the evaluation of a directory
# of several formats of docs/evaluation.md:
# make eval-files MODEL=FILE PROJECTOR=FILE.
#
# examples/eval_files.rs writes the files of example/eval-files/files,
# a text, a PDF file, a workbook, a document of Word and pictures it
# draws, into a directory that is made for the run in build/eval-files
# and taken away at its end. The directory is indexed there with the
# model file MODEL and its projector PROJECTOR, a model that embeds
# images, and the time of that run and the most memory it had are
# printed where the system has the time of GNU; then indexed again
# with --store off, for the length of an index that keeps no original
# and no text. The first index is searched for the queries of
# example/eval-files/queries.tsv, and the example prints the place of
# the picture, the cells, the page, the paragraph and the row of a
# table that each query names. The report is
# build/eval-files/<model>.txt.
#
# DOCUMENT_PREFIX and QUERY_PREFIX are what the model asks for before a
# text; nothing if they are not set. INDEX_OPTIONS is given to aildb
# index as it is: chunks of 6 lines and 400 bytes, so that a sheet and
# a section are several records and the place of a query tells them
# apart. FEATURES names the feature of a graphics card the commands
# are built with, and AILDB_DEVICE the device. OUT is another
# directory than build/eval-files, and BIN a directory that has aildb
# and examples/eval_files built already, in which case nothing is
# built. It needs no network.
#
# The report is written only by a run of which every step was done,
# the sums of the two files and the revision among them.
set -eu

[ $# -eq 2 ] || { echo "usage: tools/eval-files.sh MODEL PROJECTOR" >&2; exit 2; }
model=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
projector=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
top=$(cd "$(dirname "$0")/.." && pwd)
cd "$top"
: "${DOCUMENT_PREFIX=}"
: "${QUERY_PREFIX=}"
: "${INDEX_OPTIONS=--lines 6 --bytes 400}"

if [ -z "${BIN-}" ]; then
	# shellcheck disable=SC2086
	cargo build --release ${FEATURES:+--features "$FEATURES"} --example eval_files --bin aildb
	# where cargo put them
	BIN=${CARGO_TARGET_DIR:-target}/release
fi
bin=$BIN
: "${OUT=build/eval-files}"
mkdir -p "$OUT"
out=$(cd "$OUT" && pwd)
name=$(basename "$model")
report=$out/$name.txt
# a link is no report, whether what it names is there or not
if [ -L "$report" ] || { [ -e "$report" ] && [ ! -f "$report" ]; }; then
	echo "tools/eval-files.sh: $report is no file of a report: it was left as it is" >&2
	exit 2
fi
# what the run writes beside its report: a directory of its own, with
# a name that nothing has, which is all that is taken away
work=
ended() {
	status=$?
	if [ "$status" -ne 0 ] && [ -n "$work" ] && [ -f "$work/report.part" ]; then
		cat "$work/report.part" >&2
	fi
	[ -n "$work" ] && rm -rf "$work"
	exit "$status"
}
trap ended EXIT
work=$(mktemp -d "$out/run.XXXXXX")
# git is not asked which files are of the directory: it may be in a
# work tree that ignores it, as build/ is in that of this repository
export GIT_CEILING_DIRECTORIES="$out"

# aildb index of the directory $1 with the options that follow, under
# the time of GNU where there is one: its line, then its seconds and
# the most memory it had
indexed() {
	dir=$1
	shift
	if /usr/bin/time -f "%e %M" true 2> /dev/null; then
		/usr/bin/time -o "$work/time" -f "%e s, at most %M KiB of memory" \
			"$bin/aildb" index "$dir" -m "$model" --projector "$projector" \
			--document-prefix "$DOCUMENT_PREFIX" --query-prefix "$QUERY_PREFIX" "$@"
		echo "indexed in $(cat "$work/time")"
	else
		"$bin/aildb" index "$dir" -m "$model" --projector "$projector" \
			--document-prefix "$DOCUMENT_PREFIX" --query-prefix "$QUERY_PREFIX" "$@"
		echo "indexed; the time and the memory were not measured, for want of the time of GNU"
	fi
}

# what the report says of the run before its figures: the sums of the
# two files, the revision and the day. Each is asked by itself, so
# that the status of a command that fails ends the script: within the
# words of an echo, or before a pipe, it would be lost, and a report
# without a sum or without the revision would take the place of the
# one before
sum() {
	said=$(sha256sum "$1") || return
	said=${said%% *}
	# 64 digits, or the command gave no sum
	[ "${#said}" -eq 64 ] || { echo "tools/eval-files.sh: sha256sum gave no sum of $1" >&2; return 1; }
	echo "$said"
}
model_sum=$(sum "$model")
projector_sum=$(sum "$projector")
revision=$(git rev-parse HEAD)
[ -n "$revision" ] || { echo "tools/eval-files.sh: git named no revision" >&2; exit 1; }
day=$(date -u +%Y-%m-%d)

{
	echo "model $name, sha256 $model_sum"
	echo "projector $(basename "$projector"), sha256 $projector_sum"
	echo "aildb $revision, $day${FEATURES:+, built with $FEATURES}${AILDB_DEVICE:+, on $AILDB_DEVICE}"
	echo
	"$bin/examples/eval_files" make example/eval-files/files "$work/files"
	cp -R "$work/files" "$work/bare"
	echo "files $(find "$work/files" -type f | wc -l | tr -d ' '), $(find "$work/files" -type f -exec cat {} + | wc -c | tr -d ' ') bytes"
	echo
	# shellcheck disable=SC2086
	indexed "$work/files" $INDEX_OPTIONS
	echo "index with the originals: $(wc -c < "$work/files/.aildb" | tr -d ' ') bytes"
	echo
	# shellcheck disable=SC2086
	indexed "$work/bare" $INDEX_OPTIONS --store off
	echo "index with --store off: $(wc -c < "$work/bare/.aildb" | tr -d ' ') bytes"
	echo
	"$bin/examples/eval_files" run "$work/files" example/eval-files/queries.tsv
} > "$work/report.part"
# shown as this run wrote it
cat "$work/report.part"
mv "$work/report.part" "$report"
