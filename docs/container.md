# aildb in a container

`Containerfile` builds aildb with no Rust on the machine, and an image
of it: Debian 12 with git and the executable.

```
make image                    # localhost/aildb:<version> and :latest
make image-check [MODEL=FILE] # containers of it, without a network
```

podman builds it or, where there is none, docker; `CONTAINER=` names
another command and `TAG=` another name. Nothing is pushed to a
registry.

## Running it

The command of the image is `aildb`, and its directory is `/work`.
The directory that is indexed is mounted there, and the model file
beside it:

```
podman run --rm -v ~/projects/mine:/work -v ~/models:/models:ro \
       localhost/aildb index . -m /models/nomic-embed-text.gguf
podman run --rm -v ~/projects/mine:/work -v ~/models:/models:ro \
       localhost/aildb search . --text "where is the configuration read"
```

The index is the file `.aildb` of the directory, on the host: a
container keeps nothing. It names the model by the path it was given,
so the model is mounted at the same path every time. A container
needs no network.

The files a container writes are its user's. With podman that is not
run by root, the user of a container is the user of the host, and
nothing more is asked: the lines above write files that are the
user's. With docker, which runs as root,
`--user "$(id -u):$(id -g)"` makes them the user's of the host. That
option alone is wrong for such a podman, where the number of the
user of the host is another user in a container, who may not write
what is mounted: `aildb` then ends with `cannot open ./.aildb.lock:
Permission denied`. `--userns=keep-id` beside it keeps the number.
The image lets git read a work tree of any owner.

The MCP server in a container speaks on its standard input and
output, so a client starts it with `-i`:

```
podman run --rm -i -v ~/projects/mine:/work -v ~/models:/models:ro localhost/aildb mcp -d .
```

Each start of a container loads the model; a client keeps the one
container of its session.

## A host with SELinux

Where SELinux is enforced, a container reads and writes only what
has the label of containers, and a directory of the host has
another: `aildb` then ends with `Permission denied` for the file it
is to open. `:z` after what is mounted gives the directory that
label, for every container:

```
podman run --rm -v ~/projects/mine:/work:z -v ~/models:/models:ro,z \
       localhost/aildb index . -m /models/nomic-embed-text.gguf
```

The label stays on the directory. One that other programs of the
system read by its label, as the home directory of a user itself, is
not to be given another: a directory of its own is mounted, or
`--security-opt label=disable` runs the one container without the
separation of SELinux and changes no label.

## A graphics card

The image is built for the processor, with the features of the
usual build: the engine of texts and images, the engine of speech
and the decoders of video (`llama,whisper,video`, which
`Containerfile` names and the archive of a release for Linux has
too). `FEATURES` is all of them, so a variant names those three
with what it adds. For a card of NVIDIA that is the feature `cuda`,
in an image that has the toolkit of CUDA on the system of the
build, which `BASE` names:

```
make image FEATURES=llama,whisper,video,cuda \
     BASE=docker.io/nvidia/cuda:13.3.1-devel-rockylinux8 TAG=localhost/aildb-cuda:0.3.0
```

The executable has the libraries of CUDA in it but for the one of
the driver ([embedding.md](embedding.md)), so the last stage is the
same Debian, and the host gives a container its cards and that
library with the toolkit of NVIDIA for containers: `--gpus all` of
docker, `--device nvidia.com/gpu=all` of podman.

```
docker run --rm --gpus all -v ~/projects/mine:/work -v ~/models:/models:ro \
       localhost/aildb-cuda index . -m /models/nomic-embed-text.gguf
```

`aildb devices` in such a container lists the card, and
`make image-check GPU=1` asks for it. Without the cards the
executable of that image does not start, since the library of the
driver is not there: it is an image for hosts that have a card, and
the other one is for the rest. Its executable is 714 MB and the
image 1.47 GB, where the image for the processor is 258 MB.

## What was checked

`make image-check` runs containers of the image without a network,
each with a directory of the host at `/work` and the user of the
host. They print the version, build an index of three records, check
it, search it by a vector with a filter and with the data, compact
it, and answer a call of the MCP server, and `aildb` without a
command prints its help. The git of
the image makes a work tree of three files and one that it ignores.
With `MODEL=FILE`, whose directory is mounted to be read, that tree
is indexed, three records with `"git":true`, and a search in words
finds the file it is to find. What the containers print is compared
with lines that are in the script, and every file they left is to be
the user's.

On 2026-12-06, with docker 29.10.1 on Linux, the image was built
under another name than its own (`TAG=`), and `make image-check`
passed without a model and with the GGUF of nomic-embed-text v1.5.

On 2026-12-07, with podman 5.7.0 that is not run by root, on Linux
under WSL 2, at the revision `ba33079`: `make image` built the image,
and `make image-check` failed, each container ending with `cannot
open i.aildb.lock: Permission denied`, since the script gave a
container the number of the user of the host. With
`--userns=keep-id` for such a podman, which the script now gives, it
passed without a model and with the same model file. It passed so
again the same day with the image whose executable is built on
AlmaLinux 8 ([install.md](install.md)).

On 2026-12-09, on a host with SELinux that is enforced: Fedora
CoreOS 45.20261118.3.1 as a virtual machine of QEMU, podman 6.2.0
that is not run by root, the image built by docker on the
development machine at the revision `9d693bf` and loaded there from
a file. A container that was given a directory of the home of the
user ended with `cannot open records.jsonl: Permission denied` and
the status 4; with `:z` it built the index, and the files of the
directory then had the type `container_file_t`; with
`--security-opt label=disable` and no `:z` it built one in another
directory, whose files kept the type `user_home_t`.
`tools/image-check.sh` passed there without a model and with the
GGUF of nomic-embed-text v1.5, whose directory kept its type.

The same day, on the development machine, which has a GeForce RTX
3050 of 4 GB with the driver 620.70.10, docker 29.10.1 and the
toolkit of NVIDIA for containers 1.20.2: `make image` with
`FEATURES=llama,cuda` and
`BASE=docker.io/nvidia/cuda:13.3.1-devel-rockylinux8` built the image
under another name, once the compiler of CUDA was told `-fPIC`
(`CUDAFLAGS` in `Containerfile`), without which the executable was
not linked. `make image-check GPU=1` passed without a model and with
the GGUF of nomic-embed-text v1.5, each container given the card by
`--gpus all`: `devices` listed `CUDA0`, and the work tree was indexed
and searched in words with the model on it. A container of that
image without the card ended with `libcuda.so.1: cannot open shared
object file`. podman with a card was not run: the machine has none.
