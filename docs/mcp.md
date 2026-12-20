# The MCP server

`aildb mcp` is a server of the Model Context Protocol on its standard
input and output: an agent that speaks the protocol, such as Claude
Code or Codex, starts it and calls its one tool, `search`. It is the
same executable as the commands; there is no other program and no
server that stays when the client ends.

```
aildb mcp -d DIRECTORY [--stale] [-t N] [--gpu-layers N] [--device NAME]
aildb mcp -s FILE [-m MODEL [--projector FILE] [--query-prefix TEXT]] [-t N] [--gpu-layers N] [--device NAME]
```

| Option | Is |
|---|---|
| `-d`, `--directory DIRECTORY` | a directory that `aildb index` indexed ([index.md](index.md)); a query is words |
| `--stale` | with `-d`: search the index as it is, without a refresh before each call |
| `-s`, `--snapshot FILE` | the file of an index, such as one that `aildb build` wrote |
| `-m`, `--model FILE` | with `-s`: the model that embeds a query in words. Without it a query is a vector |
| `--projector FILE` | with `-s` and `-m`: the projector of a model that embeds images, if the vectors of the file are of the model with it ([embedding.md](embedding.md#a-model-of-images)). With `-d` the projector is that of the index |
| `--query-prefix TEXT` | with `-s` and `-m`: what is put before the words of a query |
| `-t`, `--threads N`, `--gpu-layers N`, `--device NAME` | of the engine, as for `aildb embed` |

## What stays between two calls

The process is the client's: it lives as long as the session. The
model is loaded once, when the server starts, and the file of the
index stays mapped. Before a call the server looks at the file, and
maps it again if it has another length or time or, where the system
tells, is another file: so it reads what another process appended,
and the new file that `aildb compact` or a run that made the index
anew put in the place of the old one.

With `-d` and without `--stale` each call first refreshes the index
as `aildb index DIRECTORY` does, with the model that is loaded: a
file that was written since the call before is found. If another
process holds the lock the call does not wait, and searches what is
published. If the index was made anew with another model, the
refresh embeds with that model and not with the one the server had,
which it finds under the lock of the index, and that model is then
loaded in the place of the one the server had.

## The tool

`search` takes:

| Argument | Is |
|---|---|
| `query` | what to find, in words; with `-s` and no `-m` it is `vector` instead, a number for each dimension of the index |
| `limit` | how many results at most, 1 to 100; 10 if it is not given |
| `filters` | strings, the filters of `aildb search` ([usage.md](usage.md#filters)): for a directory `language=rust`, `path^=src/`, `start>=100` |
| `recall` | a share above 0 and at most 1, as `-r` of `aildb search`: fewer groups are scored and results may be missed. Without it the search is exact |
| `min_score` | a number, as `--min-score` of `aildb search` ([usage.md](usage.md#a-least-score)): only the results of at least this score, which may be none. Without it the nearest results are given whatever their scores |

Its result has the records as text, for the model that reads it, and
as `structuredContent`:

```
{"results":[{"rank":1,"score":0.8731268,"name":"src/store/reader.rs:41-80",
  "fields":{"end":80,"language":"rust","path":"src/store/reader.rs","start":41},
  "text":"...",
  "source":{"path":"src/store/reader.rs","format":"text","lines":[41,80]}}]}
```

`text` is the data of the record, the text of a chunk for a
directory, or `null` for an index that keeps none and for a picture,
which has no text.

`source` is of a record of the index of a directory: the file it is
of and its place in it, the same object that `aildb search` prints
of the record ([index.md](index.md#the-source-of-a-result)), and a
line of the text says it in words, under the name of the record,
but for a text, whose name has its lines:

```
1. prices.xlsx:Prices!A2:F40 (score 0.61)
prices.xlsx (xlsx): sheet "Prices", cells A2:F40
```

No byte of a file is in a result. The bytes of a picture, a workbook
or a document are in the index as the original of the path, which
`aildb original` writes and a program that calls the library reads
(`index::original`).

A result may be of a PDF file of which the index has not every page
([index.md](index.md)). The `structuredContent` then has a second
member, `partial`, with each such file among the results and the
numbers of its pages that could not be read, and the text ends with
a line for each:

```
{"results":[...],"partial":[{"path":"manuals/pump.pdf","pages":[2,17]}]}
```

```
Of manuals/pump.pdf the index has not the pages 2, 17, which could not be read.
```

What those pages say is in no result, so an answer from the results
may lack it. A search whose results are of no such file has no
`partial`.

In the same way a result may be of a recording or a video of which
a track was not read whole. The `structuredContent` then has
`incomplete`, with the `path`, the `track` and the `reason` of each
such file among the results, and the text has a line for each:

```
Of films/visit.webm the index has not all of its sound: its sound is of a codec that is not read: opus.
```

## What is a failure

A server that cannot serve does not start: a directory without an
index, a file that is no index, a model that cannot be loaded or has
another dimension than the index end the command with the status and
the line of [usage.md](usage.md#exit-statuses), before a client is
answered.

A search that cannot be made, for arguments that are wrong, an engine
that fails or a file that became invalid, is a result with
`isError` true and a text that starts with `The search failed:`; the
server goes on. A tool that is not `search` is the error -32602 of
the protocol, a method the server has not -32601, a line that is no
JSON -32700. A notification is not answered. When the input ends the
server ends with status 0.

The versions of the protocol that are answered as asked are
2025-06-18, 2025-03-26 and 2024-11-05; a client that asks for another
is answered with the first.

## How it is added to a client

The directory is indexed once, with its model, and the server is
named by the path of the executable. For Claude Code:

```
aildb index /path/to/repository -m /path/to/model.gguf
claude mcp add aildb -- /path/to/aildb mcp -d /path/to/repository
```

For Codex, in `~/.codex/config.toml`:

```
[mcp_servers.aildb]
command = "/path/to/aildb"
args = ["mcp", "-d", "/path/to/repository"]
```

Codex asks before each call of a tool of a server; `codex exec`,
which has no one to ask, refuses the call ("MCP tool call requires
approval") unless it is started with `--approve-for-me`.

Where the executable is one of Linux and the client runs on Windows,
the command is `wsl.exe` and the rest are its arguments, with the
paths as Linux has them:

```
claude mcp add aildb -- wsl.exe -d Ubuntu -- /path/to/aildb mcp -d /path/to/repository
```

A client that waits a set time for a server to start, as Codex does
(`startup_timeout_sec`), may give its model no tool when the
distribution has to be started first.

## What was checked

One test of `tests/mcp.rs` indexes a text, a PDF file, a workbook, a
document of Word with a table, a picture of PNG and one of JPEG, and
asks the tool and `aildb search --text` for each: the `source` of
the two is the same object, that of the format, the text of the
tool says it in a line but for the text, a picture has no text in
either, and a
record of an index that `aildb build` made has no source though its
fields are those of one. Another indexes two texts that have the
name of a PDF file, of two lines and of one, beside a PDF file: the
source of each text is its lines from the tool and from the command,
and only the PDF file has a page.

`tests/mcp.rs` starts the command with the engine of the tests and
speaks the protocol on its pipes: the handshake and the list of the
tools, searches with a limit, filters and `recall`, a file written
between two calls, an append and a compaction by another process and
an index made anew with another model between two calls, with a
file that is new at the next one, `--stale`,
the messages a client gets wrong, the file of an index by a vector
and by words, a least score that leaves one result and one that
leaves none, a result of a PDF file of which a page was not read
and one of another file beside it, and the servers that do not
start. By hand on
2026-12-06 a session with the GGUF of nomic-embed-text answered four
searches of an indexed directory.

On 2026-12-07 the two clients were tried on Windows 11, each with the
lines above:

- Claude Code 2.1.337, with the executable of the archive for Linux
  of `make dist` at the revision `557128f`, started through
  `wsl.exe`, and the twelve documents of `docs/` indexed with the
  GGUF of nomic-embed-text v1.5. `claude mcp get aildb` said
  `Connected`, and a session that was asked for what an interruption
  leaves when the power is lost called `search` with those words and
  a limit of 2 and was given `durability.md:101-121` and
  `durability.md:1-21`.
- Codex 0.172.0, with an executable built on Windows without the
  embedding engine, at the revision `c2174b9`, and `mcp -s` of an
  index of three records: `codex mcp get aildb` showed the server,
  and `codex exec --approve-for-me` called `search` with a vector and
  a limit of 2 and was given `north` with 0.970495 and `up` with
  0.21566555, the scores of `tools/image-check.sh`. Without
  `--approve-for-me` the call was refused, as said above. With
  `wsl.exe` as the command Codex gave its model no tool of the
  server that time, and why was not found.
- Codex 0.172.0 again, later that day, with a search in words and
  the twelve documents of `docs/` indexed with the same model, the
  server given by `-c mcp_servers.aildb.command=` and
  `-c mcp_servers.aildb.args=` on the line of `codex exec
  --approve-for-me`. With the executable of the archive for Windows
  of the workflow, its run 47753227972, and `mcp -d`, it called
  `search` with the words of a question and a limit of 2 and was
  given `docs/durability.md:47-65` with 0.7640898 and
  `docs/durability.md:66-82` with 0.6649828, what `aildb search
  --text` printed for those words. With `wsl.exe` as the command and
  the executable for Linux of `557128f` it called the tool too and
  was given the same two records, with 0.7641282 and 0.6650288. A
  server that has not answered within the time Codex gives it to
  start (`startup_timeout_sec` of its table) gives the model no
  tool, and `codex exec` prints nothing of it: with 0.05 seconds
  there the model said that it had no such tool. The server started
  through `wsl.exe` answered `initialize` 0.37 seconds after it was
  started; a distribution that is not running yet takes longer.
