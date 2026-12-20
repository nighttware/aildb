---
title: The MCP server
last-verified: 2026-12-06
sources: docs/mcp.md, src/mcp/mod.rs, tests/mcp.rs
status: current
---

# The MCP server

What was chosen for step 7 on 2026-12-06. It waits for review.

- **The protocol is written here, with `serde_json`, and no SDK.**
  A server of one tool on the standard input and output is five
  methods of JSON-RPC, a line each. The SDK `rmcp` brings an
  asynchronous runtime and many crates into an executable that has
  no other use for them at this step. If the server is to have
  resources, prompts or another transport, the SDK is looked at
  again.
- **The server is a command of the one executable**, `aildb mcp`,
  and the process is the client's. It is what keeps a model loaded
  between searches without a daemon: the model is loaded when the
  server starts, so a target that cannot be searched fails before
  the handshake.
- **The file is mapped again when its length, its time or, on Unix,
  its inode number is another.** An append changes the length, a
  compaction the file. On Windows there is no such number in the
  standard library, and a file replaced by one of the same length
  and the same time would not be seen. It is left so (2026-12-06):
  the time of a file on NTFS has a grain of 100 nanoseconds, and a
  compaction writes its file anew, so the two times are the same
  only if the clock stood still. `tests/mcp.rs` passed on Windows
  in the workflow, its append and its compaction among it.
- **With `-d` a call refreshes the index first**, with the engine
  that is loaded (`index::run_with`), so that an agent that edits
  files finds its own edits. `--stale` is for a directory that
  another process indexes.
- **A search that failed is a result with `isError`**, not an error
  of the protocol: the model that called the tool reads why.
  Errors of the protocol are for what the client itself got wrong.
- **`-s FILE` without a model takes a vector.** An index that
  `build` wrote has no model named in it; with `-m` the user names
  the one its vectors came from, and only its dimension can be
  checked.
- **At most 100 results a call**, and the score written with the
  digits of a binary32 as the command prints it.
- **A result says its source as one object, made in the library**
  (2026-12-15). The fields of a record already had the place, each
  format with its own keys, and a client had to know them all; the
  record has no field for the format, which was read from
  `language`, where a text has the language of its path. `source`
  is made from the fields by `index::source::of`, which the command,
  the server and a program that shows the file call, so the three
  cannot differ, and no index is written again for it. It is given
  only for an index that has the sections of a directory: a record
  of `aildb build` with fields of those names is not a file. The
  fields stay as they were, for the filters. Rejected: a field
  `format` in each record, which makes every index anew for what
  the fields say already. The names of the members (`lines`,
  `page`, `cells`, `rows`, `blocks`, `table`) and the line in words
  are choices. Waits for review.
