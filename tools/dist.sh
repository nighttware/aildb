#!/bin/sh
# tools/dist.sh -- the archive of a release: make dist.
#
# The sources of the revision REV, the tag v<version> of Cargo.toml if
# there is one and HEAD otherwise, are taken out of git into
# build/dist/src, built there, and packed with LICENSE, NOTICE and a
# file BUILD into build/dist/aildb-<version>-<machine>-<system>.tar.gz,
# with a .sha256 beside it.
#
# On Linux the executable is built in a container (Containerfile, the
# stage export), by podman or, where there is none, docker; CONTAINER
# names another command. So it needs no newer C library than the one
# of that container. With NATIVE=1, and on every other system, it is
# built by the cargo of the machine, for the machine: the archive of
# Windows and that of macOS are made on those systems. Both ways the
# executable has the features of the usual build, which Containerfile
# names for the container; the file BUILD says them.
set -eu

top=$(cd "$(dirname "$0")/.." && pwd)
cd "$top"
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
if [ -z "${REV-}" ]; then
	REV=HEAD
	git rev-parse -q --verify "v$version^{commit}" >/dev/null 2>&1 && REV="v$version"
fi
revision=$(git rev-parse "$REV^{commit}")

case $(uname -s) in
	Linux) system=linux ;;
	Darwin) system=macos ;;
	MINGW* | MSYS* | CYGWIN*) system=windows ;;
	*) echo "dist: no name for the system $(uname -s)" >&2; exit 2 ;;
esac
machine=$(uname -m)
[ "$machine" = arm64 ] && machine=aarch64
exe=aildb
[ "$system" = windows ] && exe=aildb.exe

dist=build/dist
rm -rf "$dist/src" "$dist/out" "$dist/pack"
mkdir -p "$dist/src" "$dist/out" "$dist/pack"
git archive "$revision" | tar -x -C "$dist/src"
echo "$revision" > "$dist/src.revision"

if [ "$system" = linux ] && [ -z "${NATIVE-}" ]; then
	container=${CONTAINER-}
	if [ -z "$container" ]; then
		container=docker
		command -v podman >/dev/null 2>&1 && container=podman
	fi
	"$container" build -f "$dist/src/Containerfile" --target export \
		--output "type=local,dest=$dist/out" "$dist/src"
	built="the container of Containerfile, by $container"
	features=$(sed -n 's/^ARG FEATURES=//p' "$dist/src/Containerfile")
else
	(cd "$dist/src" && cargo build --release --locked)
	cp "$dist/src/target/release/$exe" "$dist/out/$exe"
	built="$(rustc --version), on the machine"
	features=$(sed -n 's/^default = \[\(.*\)\]/\1/p' "$dist/src/Cargo.toml" | tr -d '" ')
fi

name=aildb-$version-$machine-$system
mkdir "$dist/pack/$name"
cp "$dist/out/$exe" "$dist/src/LICENSE" "$dist/src/NOTICE" "$dist/pack/$name/"
chmod 755 "$dist/pack/$name/$exe"
{
	echo "aildb $version"
	echo "revision $revision"
	echo "built for $machine-$system by $built"
	echo "features $features"
	sed -n '/^name = "llama-cpp-sys-2"/{n;s/^version = "\(.*\)"/llama-cpp-sys-2 \1/p;}' "$dist/src/Cargo.lock"
} > "$dist/pack/$name/BUILD"
tar -C "$dist/pack" -czf "$dist/$name.tar.gz" "$name"
# macOS has shasum where the others have sha256sum; both write the
# line that `sha256sum -c` reads
if command -v sha256sum >/dev/null 2>&1; then
	(cd "$dist" && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
else
	(cd "$dist" && shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256")
fi
echo "$dist/$name.tar.gz"
