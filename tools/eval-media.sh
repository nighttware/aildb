#!/bin/sh
# tools/eval-media.sh MODEL PROJECTOR -- the evaluation of the scenes
# of a video of docs/evaluation.md:
# make eval-media MODEL=FILE PROJECTOR=FILE.
#
# The files of example/eval-media/files, videos and pictures that
# tools/media-fixtures.sh drew, are copied into a directory that is
# made for the run in build/eval-media and taken away at its end,
# once for each window of WINDOWS, in milliseconds, 0 for the scenes
# without a window. examples/eval_media.rs indexes each copy with the
# model file MODEL and its projector PROJECTOR, a model that embeds
# images, with that window, and says the time and the most memory of
# the run and the records and the bytes of the index; then it asks
# the index the queries of example/eval-media/queries.tsv and prints
# the place of the scene that each names, among all records and
# among those of its video, how many are within 1 and 5, and how many
# of the first results are of one file. The report is
# build/eval-media/<model>.txt.
#
# WINDOWS is "0 1000 2000 3000 5000" if it is not set. FEATURES names
# the feature of a graphics card the example is built with, and
# AILDB_DEVICE the device. OUT is another directory than
# build/eval-media, and BIN a directory that has examples/eval_media
# built already, in which case nothing is built. Without BIN the
# example is the file that cargo says it built, wherever its
# configuration has the directory of what is built. It needs no
# network and no ffmpeg: the files are kept.
#
# The report is written only by a run of which every step was done,
# the sums of the two files and the revision among them.
set -eu

[ $# -eq 2 ] || { echo "usage: tools/eval-media.sh MODEL PROJECTOR" >&2; exit 2; }
model=$(cd "$(dirname "$1")" && pwd)/$(basename "$1")
projector=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")
top=$(cd "$(dirname "$0")/.." && pwd)
cd "$top"
: "${WINDOWS=0 1000 2000 3000 5000}"

if [ -n "${BIN-}" ]; then
	example=$BIN/examples/eval_media
else
	# cargo says where it put the example, a line of JSON for each
	# thing it built: the directory is target, or CARGO_TARGET_DIR, or
	# what a file of its configuration names, which may be above this
	# directory or in that of the user
	# shellcheck disable=SC2086
	said=$(cargo build --release ${FEATURES:+--features "$FEATURES"} --example eval_media \
		--message-format=json-render-diagnostics)
	example=$(printf '%s\n' "$said" |
		sed -n 's/^{"reason":"compiler-artifact".*"name":"eval_media".*"executable":"\([^"]*\)".*$/\1/p' |
		tail -n 1 | sed 's/\\\\/\//g')
	[ -n "$example" ] || { echo "tools/eval-media.sh: cargo named no executable of the example eval_media" >&2; exit 1; }
fi
[ -f "$example" ] || { echo "tools/eval-media.sh: $example is no file: the example eval_media is not built there" >&2; exit 1; }
: "${OUT=build/eval-media}"
mkdir -p "$OUT"
out=$(cd "$OUT" && pwd)
name=$(basename "$model")
report=$out/$name.txt
# a link is no report, whether what it names is there or not
if [ -L "$report" ] || { [ -e "$report" ] && [ ! -f "$report" ]; }; then
	echo "tools/eval-media.sh: $report is no file of a report: it was left as it is" >&2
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

# the sums of the two files, the revision and the day, each asked by
# itself, so that the status of a command that fails ends the script
sum() {
	said=$(sha256sum "$1") || return
	said=${said%% *}
	# 64 digits, or the command gave no sum
	[ "${#said}" -eq 64 ] || { echo "tools/eval-media.sh: sha256sum gave no sum of $1" >&2; return 1; }
	echo "$said"
}
model_sum=$(sum "$model")
projector_sum=$(sum "$projector")
revision=$(git rev-parse HEAD)
[ -n "$revision" ] || { echo "tools/eval-media.sh: git named no revision" >&2; exit 1; }
day=$(date -u +%Y-%m-%d)

{
	echo "model $name, sha256 $model_sum"
	echo "projector $(basename "$projector"), sha256 $projector_sum"
	echo "aildb $revision, $day${FEATURES:+, built with $FEATURES}${AILDB_DEVICE:+, on $AILDB_DEVICE}"
	echo "files $(find example/eval-media/files -type f | wc -l | tr -d ' '), $(find example/eval-media/files -type f -exec cat {} + | wc -c | tr -d ' ') bytes"
	for window in $WINDOWS; do
		echo
		cp -R example/eval-media/files "$work/$window"
		"$example" "$work/$window" example/eval-media/queries.tsv "$model" "$projector" "$window"
	done
} > "$work/report.part"
# shown as this run wrote it
cat "$work/report.part"
mv "$work/report.part" "$report"
