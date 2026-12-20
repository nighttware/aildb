# The executable built in a container, and an image of it.
#
#   make image   the last stage: aildb with git, for
#                docs/container.md
#   make dist    the stage `export`, whose one file is the executable
#                of the archive for Linux
#
# The first stage is AlmaLinux 8, whose C library is of the version
# 2.28, so the executable needs no newer one than that; the C++
# library is linked in. The compiler is the GCC 13 that the system
# has beside its own, since llama.cpp is not built by GCC 8, and Rust
# is the stable toolchain of rustup.
#
# For a graphics card of NVIDIA, BASE names an image of that system
# with the toolkit of CUDA and FEATURES the feature with it
# (docs/container.md).

ARG BASE=docker.io/library/almalinux:8
FROM $BASE AS build
RUN dnf install -y gcc-toolset-13-gcc gcc-toolset-13-gcc-c++ \
      gcc-toolset-13-libstdc++-devel cmake make clang-devel \
 && dnf clean all
ENV PATH=/root/.cargo/bin:/opt/rh/gcc-toolset-13/root/usr/bin:$PATH
RUN curl -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
WORKDIR /src
COPY . .
# which parts the executable has: those of the usual build, the
# engine of texts and images, the engine of speech and the decoders
# of video, which the archive of a release for Linux and the image
# have as the archives of the other systems do. The two decoders
# and whisper.cpp are compiled by the C and the C++ compiler above,
# and need nothing more. A variant names them all with what it adds
# (docs/container.md)
ARG FEATURES=llama,whisper,video
# the compiler of CUDA is told what the others are told by cargo: its
# objects are linked into an executable that is loaded anywhere
ENV CUDAFLAGS=-fPIC
RUN cargo build --release --locked --no-default-features \
      --features "$FEATURES,static-stdcxx" \
 && cp target/release/aildb /aildb

FROM scratch AS export
COPY --from=build /aildb /aildb

FROM docker.io/library/debian:12-slim
# git lists the files of a work tree that is indexed
RUN apt-get update \
 && apt-get install -y --no-install-recommends git \
 && rm -rf /var/lib/apt/lists/* \
 && git config --system --add safe.directory '*'
COPY --from=build /aildb /usr/local/bin/aildb
COPY LICENSE NOTICE /usr/share/doc/aildb/
WORKDIR /work
ENTRYPOINT ["aildb"]
CMD ["--help"]
