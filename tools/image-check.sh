#!/bin/sh
# tools/image-check.sh -- the image of make image run without a
# network: make image-check.
#
# Containers of TAG (localhost/aildb:<version>), each with a directory
# of the host mounted at /work and the user of the host, print the
# version, build an index, check it, search it, compact it and answer
# a call of the MCP server, and what they print is compared with what
# is expected. The git of the image makes a work tree there. With
# MODEL=FILE, a file of GGUF that is mounted to be read, that work
# tree is indexed, which leaves out the file that git ignores, and
# searched in words. With GPU=1 the containers are given the graphics
# cards of the host, by the toolkit of NVIDIA for containers: the
# image, built for one (docs/container.md), is to list a card, and the
# model is computed on it. On a host with SELinux what is mounted is
# given the label that lets a container read and write it (`:z`), and
# the model file is copied beside the work first, so that no directory
# of the user is given another label.
#
# podman runs the containers or, where there is none, docker;
# CONTAINER names another command.
set -eu

top=$(cd "$(dirname "$0")/.." && pwd)
cd "$top"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
tag=${TAG-localhost/aildb:$version}
container=${CONTAINER-}
if [ -z "$container" ]; then
	container=docker
	command -v podman >/dev/null 2>&1 && container=podman
fi

work=$(mktemp -d "${TMPDIR:-/tmp}/aildb-image-check.XXXXXX")
trap 'rm -rf "$work"' EXIT
mkdir "$work/w" "$work/w/tree"
cat > "$work/w/records.jsonl" <<'RECORDS'
{"name":"east","vector":[1,0,0],"fields":{"n":1},"data":"the east"}
{"name":"north","vector":[0,1,0],"fields":{"n":2},"data":"the north"}
{"name":"up","vector":[0,0,1],"fields":{"n":3},"data":"up"}
RECORDS
printf 'A zebra has stripes.\n' > "$work/w/tree/animals.txt"
printf 'A hammer drives a nail.\n' > "$work/w/tree/tools.txt"
printf 'A secret that git ignores.\n' > "$work/w/tree/secret.txt"
printf 'secret.txt\n' > "$work/w/tree/.gitignore"

# with SELinux a container may read and write only what has its
# label: `:z` gives it to what is mounted
label=
if command -v selinuxenabled >/dev/null 2>&1 && selinuxenabled; then
	label=z
fi
models=
if [ -n "${MODEL-}" ]; then
	from=$(cd "$(dirname "$MODEL")" && pwd)
	if [ -n "$label" ]; then
		mkdir "$work/models"
		cp "$MODEL" "$work/models/"
		from=$work/models
	fi
	models="-v $from:/models:ro${label:+,$label}"
	model=/models/$(basename "$MODEL")
fi
# the user of the host in a container. podman that is not run by root
# gives a container numbers of its own for its users, and the number
# of the user of the host is then another user there, who may not
# write what is mounted: --userns=keep-id keeps the number
user="--user $(id -u):$(id -g)"
case $(basename "$container") in
	podman) [ "$(id -u)" -eq 0 ] || user="--userns=keep-id $user" ;;
esac
# the cards of the host, and the model on the first of them: a run
# fails if the image has none
gpu=
if [ -n "${GPU-}" ]; then
	gpu="--gpus all -e AILDB_DEVICE=gpu"
	case $(basename "$container") in
		podman) gpu="--device nvidia.com/gpu=all -e AILDB_DEVICE=gpu" ;;
	esac
fi
# a container of the image: its command is aildb unless ENTRY names
# another, and its directory is /work or below it
run() {
	at=$1
	shift
	# shellcheck disable=SC2086
	"$container" run --rm -i --network none $user $gpu \
		-v "$work/w:/work${label:+:$label}" $models -w "/work$at" ${ENTRY:+--entrypoint "$ENTRY"} "$tag" "$@"
}
bytes='s/"bytes[a-z_]*":[0-9]*/"bytes":N/g'
{
	run "" --version
	run "" build i.aildb -r records.jsonl --int8 | sed "$bytes"
	run "" check i.aildb | sed "$bytes"
	run "" search i.aildb -x 0.1,0.9,0.2 -k 2 --data
	run "" search i.aildb -x 1,0,0 -f 'n>=2' -k 1
	run "" compact i.aildb | sed "$bytes"
	printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"search","arguments":{"vector":[0,0,1],"limit":1}}}' |
		run "" mcp -s i.aildb | grep -o '"name":"[a-z]*"' | tail -1
	# no command is a usage error, with the help
	run "" 2>&1 | head -1
	ENTRY=git run /tree init -q .
	ENTRY=git run /tree add .
	ENTRY=git run /tree -c user.name=check -c user.email=check@example.invalid commit -q -m files
	ENTRY=git run /tree ls-files | tr '\n' ' '
	echo
	if [ -n "$gpu" ]; then
		run "" devices | grep -o '"kind":"gpu"' | head -1
	fi
	if [ -n "$models" ]; then
		run /tree index . -m "$model" | grep -o '"records":[0-9]*,\|"git":[a-z]*' | tr -d '\n'
		echo
		run /tree search . --text 'an animal with stripes' -k 1 | grep -o '"name":"[^"]*"'
	fi
} > "$work/got" 2> "$work/err" || {
	cat "$work/got" "$work/err" >&2
	echo "image-check: a command of the image failed" >&2
	exit 1
}
cat > "$work/expected" <<EXPECTED
aildb $version
{"records":3,"dimension":3,"measure":"cosine","bytes":N}
{"version":1,"dimension":3,"measure":"cosine","records":3,"removed":0,"segments":1,"groups":0,"int8":1,"sequence":1,"bytes":N,"tail":0,"sections":{},"attachments":0,"attached":0,"stored":0,"detached":0}
{"rank":1,"score":0.970495,"name":"north","fields":{"n":2},"data":"the north"}
{"rank":2,"score":0.21566555,"name":"up","fields":{"n":3},"data":"up"}
{"rank":1,"score":0,"name":"north","fields":{"n":2}}
{"records":3,"bytes":N,"bytes":N}
"name":"up"
A local vector database in one file
.gitignore animals.txt tools.txt 
EXPECTED
if [ -n "$gpu" ]; then
	printf '"kind":"gpu"\n' >> "$work/expected"
fi
if [ -n "$models" ]; then
	printf '"records":3,"git":true\n"name":"animals.txt:1-1"\n' >> "$work/expected"
fi
if ! diff "$work/expected" "$work/got"; then
	cat "$work/err" >&2
	echo "image-check: the image printed other lines than expected" >&2
	exit 1
fi
# what the containers wrote is the user's of the host
if [ -n "$(find "$work/w" ! -user "$(id -u)" | head -1)" ]; then
	echo "image-check: a container left a file that is not the user's" >&2
	exit 1
fi
echo "image-check: $tag passed"
