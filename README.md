# aildb

A local, file-based vector database in one executable. It turns data into embeddings, stores them in one portable file and gives the nearest records back for a query. It computes the embeddings itself, from a model file on the disk, with llama.cpp linked into it: no server is run and nothing else is installed.

It is a command line, a server of the Model Context Protocol and a library for a program in Rust, for Linux, Windows and macOS. Its desktop client is a program of its own, [aildb-desktop](https://github.com/nighttware/aildb-desktop).

Since its version 0.3.0 aildb is written in Rust. The versions before it were written in [AIL](https://github.com/CristianosLeite/ail), and their sources are in the history of this repository, at the tag `v0.2.3`; their files are not read: the file format and the interface were designed again.

## A directory, searched in words

After the first command, which names the model once, a directory is searched in words and its index follows the files by itself, with no service and no watcher:

```
aildb index ~/src/project -m ~/models/nomic-embed-text.gguf --document-prefix "search_document: " --query-prefix "search_query: "
aildb search ~/src/project --text "what happens when a build is interrupted" -k 5 --data
```

The index is one file, `~/src/project/.aildb`, with the model, the prefixes and the list of the files in it. A search looks at the files first and embeds what changed, committed or not. [docs/install.md](docs/install.md) is the whole way from nothing, [docs/index.md](docs/index.md) what the index of a directory is, and [docs/embedding.md](docs/embedding.md) the embedding engine and its models.

## Install

Take the archive of a [release](https://github.com/nighttware/aildb/releases) for the system, from the version 0.3.0 on, which has the one executable:

```
sha256sum -c aildb-0.4.1-x86_64-linux.tar.gz.sha256
tar -xzf aildb-0.4.1-x86_64-linux.tar.gz
aildb-0.4.1-x86_64-linux/aildb --version
```

Or build it from the sources, with Rust 1.90 or later, CMake, a C++ compiler and libclang, which the build of llama.cpp needs:

```
make            # target/release/aildb
make test       # the tests; no model file and no network
```

The features `cuda`, `vulkan` and `metal` build the embedding engine for a graphics card (`cargo build --release --features vulkan`); [docs/embedding.md](docs/embedding.md#a-graphics-card) says what each needs and what was measured.

## Use

An index of one's own records is made from a file with a line of JSON for each: a name, a vector, and if wanted fields to filter by and data to get back.

```
printf '%s\n' \
  '{"name":"east","vector":[1,0],"fields":{"kind":"wind","n":1},"data":"the east wind"}' \
  '{"name":"north","vector":[0,1],"fields":{"kind":"wind","n":2}}' \
  '{"name":"north-east","vector":[1,1],"fields":{"kind":"point","n":3}}' > records.jsonl
```

`build` makes the index:

```
$ aildb build index.aildb -r records.jsonl
{"records":3,"dimension":2,"measure":"cosine","bytes":456}
```

`search` prints the nearest records for a query, as JSON Lines; `-f` keeps the records whose fields pass a filter, and `--data` gives the data of each back:

```
$ aildb search index.aildb -x 2,1 -k 2 --data
{"rank":1,"score":0.94868326,"name":"north-east","fields":{"kind":"point","n":3},"data":""}
{"rank":2,"score":0.8944272,"name":"east","fields":{"kind":"wind","n":1},"data":"the east wind"}
$ aildb search index.aildb -x 2,1 -f 'kind=wind' -k 1
{"rank":1,"score":0.8944272,"name":"east","fields":{"kind":"wind","n":1}}
```

`check` reads every byte of an index and says what it has:

```
$ aildb check index.aildb
{"version":1,"dimension":2,"measure":"cosine","records":3,"removed":0,"segments":1,"groups":0,"int8":0,"sequence":1,"bytes":456,"tail":0,"sections":{}}
```

The measures are the cosine, the Euclidean distance and the inner product. A large index can keep its vectors as integers of 8 bits too (`--int8`) and in groups (`-g`), with which a search reads less and prints the same, or with `--recall` reads a part and may miss records. `aildb mcp` serves the search of a directory or of a file to a client such as Claude Code or Codex, with the model kept loaded between calls. [docs/usage.md](docs/usage.md) has every command, option, line of output and exit status.

## Glama

The MCP server has a page on [Glama](https://glama.ai/mcp/servers/nighttware/aildb), where its tool and its quality score are shown and it can be tried in the MCP Inspector before it is installed.

## More

- [docs/usage.md](docs/usage.md): the commands in full
- [docs/install.md](docs/install.md): from an archive and a model file to a directory searched in words
- [docs/index.md](docs/index.md): `aildb index` and `aildb search --text`, the index of a directory that follows its files
- [docs/embedding.md](docs/embedding.md): the embedding engine: a model file of GGUF, `aildb embed`, `aildb devices` and a graphics card
- [docs/mcp.md](docs/mcp.md): `aildb mcp`, the MCP server, and how it is added to a client
- [docs/container.md](docs/container.md): aildb in a container: the image, a directory and a model that are mounted
- [docs/format.md](docs/format.md): the file of an index and what a reader checks
- [docs/durability.md](docs/durability.md): what a writer leaves when it is interrupted or power is lost
- [docs/performance.md](docs/performance.md): the time of a search at 10,000, 100,000 and 1,000,000 records
- [docs/evaluation.md](docs/evaluation.md): `make eval`, how well queries find their lines
- [docs/TODO.md](docs/TODO.md): what is left to do, and [docs/BACKLOG.md](docs/BACKLOG.md): what is done
- [AGENTS.md](AGENTS.md): guidance for AI coding agents, and the rules of the repository

## License

Copyright 2026 Cristiano Leite. [Apache License 2.0](LICENSE). An executable of aildb has llama.cpp in it, under the MIT License: [NOTICE](NOTICE) goes with every copy.
