#!/bin/sh
# tools/dist-check.sh [ARCHIVE] -- the archive of make dist for Linux
# run where there is no Rust, no git and no network: make dist-check.
#
# The archive is checked against its .sha256 and unpacked, and a
# container of IMAGE without a network has its executable build an
# index, check it and search it, and compares what they print with
# what is expected. IMAGE is almalinux:8 unless it is named, the
# oldest system the archive is built for. It also says which C library the
# executable asks for. The engine is not asked for an embedding: that
# needs a model file, which make dist-check MODEL=FILE gives it, and
# then a directory is indexed and searched in words too. The file
# BUILD is to name the engine of speech and the decoders of video
# among the features. With SPEECH_MODEL, a model file of whisper.cpp,
# and SPEECH, a WAV file in which someone speaks, the recording is
# indexed and a passage of it is found; with PROJECTOR, the projector
# of MODEL, a video of tests/media is, and its three scenes are. What
# is asked for in part is refused before anything is run, with the
# status 2: a model of speech without its recording or the reverse,
# and either, or a projector, without MODEL.
#
# Without ARCHIVE it is the archive of the sources that make dist took
# out last, by their version and for this machine; where there are
# none, it is to be named. DIST is build/dist unless it is named.
#
# podman runs the container or, where there is none, docker; CONTAINER
# names another command.
set -eu

top=$(cd "$(dirname "$0")/.." && pwd)
cd "$top"
fail() {
	echo "dist-check: $1" >&2
	exit 2
}
[ -z "${SPEECH_MODEL-}" ] || [ -n "${SPEECH-}" ] || fail "SPEECH_MODEL needs SPEECH, a WAV file to hear"
[ -z "${SPEECH-}" ] || [ -n "${SPEECH_MODEL-}" ] || fail "SPEECH needs SPEECH_MODEL, a model file of whisper.cpp"
[ -z "${SPEECH_MODEL-}" ] || [ -n "${MODEL-}" ] || fail "SPEECH_MODEL needs MODEL, which embeds what is heard"
[ -z "${PROJECTOR-}" ] || [ -n "${MODEL-}" ] || fail "PROJECTOR needs MODEL, the model it is of"
for file in "${MODEL-}" "${SPEECH_MODEL-}" "${SPEECH-}" "${PROJECTOR-}"; do
	[ -z "$file" ] || [ -f "$file" ] || fail "there is no file $file"
done
dist=${DIST-build/dist}
archive=${1-}
if [ -z "$archive" ]; then
	[ -f "$dist/src/Cargo.toml" ] || fail "$dist has the sources of no archive: name the archive"
	version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$dist/src/Cargo.toml" | head -1)
	machine=$(uname -m)
	[ "$machine" = arm64 ] && machine=aarch64
	archive=$dist/aildb-$version-$machine-linux.tar.gz
	[ -f "$archive" ] || fail "there is no $archive, the archive of the sources in $dist/src"
fi
image=${IMAGE-docker.io/library/almalinux:8}
container=${CONTAINER-}
if [ -z "$container" ]; then
	container=docker
	command -v podman >/dev/null 2>&1 && container=podman
fi

(cd "$(dirname "$archive")" && sha256sum -c "$(basename "$archive").sha256")
work=$(mktemp -d "${TMPDIR:-/tmp}/aildb-dist-check.XXXXXX")
trap 'rm -rf "$work"' EXIT
chmod 755 "$work"
tar -xzf "$archive" -C "$work"
dir=$(ls "$work")
for f in aildb LICENSE NOTICE BUILD; do
	[ -f "$work/$dir/$f" ] || { echo "dist-check: $archive has no $f" >&2; exit 1; }
done
# an executable that hears and decodes a video, as the usual build
for feature in llama whisper video; do
	sed -n 's/^features //p' "$work/$dir/BUILD" | tr ',' '\n' | grep -qx "$feature" || {
		echo "dist-check: the archive was built without the feature $feature" >&2
		exit 1
	}
done
revision=$(sed -n 's/^revision //p' "$work/$dir/BUILD")
if [ -f "$dist/src.revision" ] && [ "$(cat "$dist/src.revision")" != "$revision" ]; then
	echo "dist-check: the archive is of $revision, not of the sources in $dist/src" >&2
	exit 1
fi

cat > "$work/records.jsonl" <<'RECORDS'
{"name":"east","vector":[1,0,0],"fields":{"n":1},"data":"the east"}
{"name":"north","vector":[0,1,0],"fields":{"n":2},"data":"the north"}
{"name":"up","vector":[0,0,1],"fields":{"n":3},"data":"up"}
RECORDS
mkdir "$work/docs"
printf 'A zebra has stripes.\n' > "$work/docs/animals.txt"
printf 'A hammer drives a nail.\n' > "$work/docs/tools.txt"
model=
if [ -n "${MODEL-}" ]; then
	cp "$MODEL" "$work/model.gguf"
	model=yes
fi
# a recording and a video, for an executable that is given a model
# of speech, and with MODEL the projector of a model of images
media=
mkdir "$work/media"
if [ -n "$model" ] && [ -n "${SPEECH_MODEL-}" ] && [ -n "${SPEECH-}" ]; then
	cp "$SPEECH_MODEL" "$work/speech.bin"
	cp "$SPEECH" "$work/media/talk.wav"
	media="--speech-model speech.bin"
fi
if [ -n "$model" ] && [ -n "${PROJECTOR-}" ]; then
	cp "$PROJECTOR" "$work/projector.gguf"
	cp tests/media/scenes.mp4 "$work/media/film.mp4"
	media="$media --projector projector.gguf"
fi
cat > "$work/run.sh" <<RUN
set -eu
cd /check
a=/check/$dir/aildb
\$a --version
\$a build i.aildb -r records.jsonl --int8 | sed 's/"bytes":[0-9]*/"bytes":N/'
\$a check i.aildb | sed 's/"bytes":[0-9]*/"bytes":N/'
\$a search i.aildb -x 0.1,0.9,0.2 -k 2 --data
\$a search i.aildb -x 1,0,0 -f 'n>=2' -k 1
\$a compact i.aildb >/dev/null
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"vector":[0,0,1],"limit":1}}}' | \$a mcp -s i.aildb | grep -o '"name":"[a-z]*"' | tail -1
if [ -n "$model" ]; then
	\$a index docs -m model.gguf | grep -o '"records":[0-9]*'
	\$a search docs --text 'an animal with stripes' -k 1 | grep -o '"name":"[^"]*"'
fi
if [ -n "$media" ]; then
	\$a index media -m model.gguf $media | grep -o '"skipped":[^]]*]'
	\$a search media --text 'what is said and shown' -k 100 > found
	[ -f media/talk.wav ] && grep -o '"name":"talk.wav:speech:' found | head -1
	[ -f media/film.mp4 ] && grep -o '"name":"film.mp4:visual:[0-9-]*"' found | sort
fi
command -v git cargo rustc >/dev/null 2>&1 && echo "the container has git or Rust" || true
RUN
cat > "$work/expected" <<EXPECTED
aildb $(sed -n 's/^aildb //p' "$work/$dir/BUILD")
{"records":3,"dimension":3,"measure":"cosine","bytes":N}
{"version":1,"dimension":3,"measure":"cosine","records":3,"removed":0,"segments":1,"groups":0,"int8":1,"sequence":1,"bytes":N,"tail":0,"sections":{},"attachments":0,"attached":0,"stored":0,"detached":0}
{"rank":1,"score":0.970495,"name":"north","fields":{"n":2},"data":"the north"}
{"rank":2,"score":0.21566555,"name":"up","fields":{"n":3},"data":"up"}
{"rank":1,"score":0,"name":"north","fields":{"n":2}}
"name":"up"
EXPECTED
if [ -n "$model" ]; then
	printf '"records":2\n"name":"animals.txt:1-1"\n' >> "$work/expected"
fi

if [ -n "$media" ]; then
	echo '"skipped":[]' >> "$work/expected"
	[ -f "$work/media/talk.wav" ] && echo '"name":"talk.wav:speech:' >> "$work/expected"
	[ -f "$work/media/film.mp4" ] && printf '"name":"film.mp4:visual:%s"\n' 0-2000 2000-4000 4000-6000 >> "$work/expected"
fi

"$container" run --rm --network none -v "$work:/check" "$image" sh /check/run.sh > "$work/got" 2> "$work/err" || {
	cat "$work/got" "$work/err" >&2
	echo "dist-check: a command of the archive failed" >&2
	exit 1
}
if ! diff "$work/expected" "$work/got"; then
	echo "dist-check: the archive printed other lines than expected" >&2
	exit 1
fi
echo "the executable asks for $(objdump -T "$work/$dir/aildb" | grep -o 'GLIBC_[0-9.]*' | sort -V | tail -1) at most, and these libraries:"
objdump -p "$work/$dir/aildb" | sed -n 's/^ *NEEDED *//p'
echo "dist-check: $archive passed in $image"
