# Durability

What a writer of an index leaves when it is interrupted, and what it
assumes of the system for a loss of power. The file is
[format.md](format.md).

## One writer

A writer takes a lock before it reads or writes anything: an exclusive
lock of the system on the file `<index>.lock`, which it makes if it is
not there and never removes. A second writer does not wait: it ends
with status 5. The lock goes when the process ends, however it ends.
A writer that ends in a process that goes on gives the lock back
itself, and does not leave it to the closing of the file. A process
that another thread starts at that moment has the lock file too, from
its fork to its exec, and the system holds the lock of a file for as
long as any process has it open: the next writer of the same process
would be told, for that instant, that another one writes.
`tests/store_writer_children.rs` takes and drops the lock while four
threads start processes.
The lock is advisory and of one machine: two machines that write one
file on a share are not kept apart.

A reader takes no lock and is never kept out.

## A new file

`build`, `compact` and the first `index` write a file that is new:

1. The whole file, its header, its segments and its root, is written
   to `.aildb-new.<process>.<number>` in the directory of the index, a
   file that was not there.
2. That file is synced.
3. It is renamed to `<index>`, which replaces what was there in one
   step. Where `index` found nothing by that name, it is given the
   name as a second one, which fails if the name is taken by then, and
   its first name is removed.
4. The directory is synced.

Until step 3 the name has what it had, or nothing. A writer that ends
before it leaves the new file, which the next writer of the index
removes, and a writer that fails removes it itself. If step 2 fails, nothing is renamed and
the status is 4. If step 4 fails, the new file has the name and the
system did not confirm that the rename is on the disk: the status is 6.

Whatever has a name beside the index already is of someone else: a
writer makes each of its files with a name that none has, and opens no
other. The name is not that of the index with more after it, which a
system may find too long.

The lock keeps other writers out, and not a program that copies or
moves a file. So before step 3 `index` and `compact` look whether what
has the name is the index they read, or nothing where they found none,
and end with 5 where it is not. An index is the same if it is the same
file, of the same length, with the same bytes in its last root.
`build` replaces whatever is there. An append looks before it writes
its root: the file is as long as the writer left it, no root is after
the last, and each block that was added since is read again and has
the head and the CRC-32 it was written with. It looks at the file, its
length and its last root again once the root is on the disk, and looks
for a root after its own before it cuts the file, writes over zeros
that could not be cut or takes back what it added: where the index was
moved in between, the command ends with 5 and the file that was moved
has what was indexed. The compaction that ends a run is of the index
that the run published, or ends with 5. Between the look and the
rename over a file that was read there is a moment in which another
program may still put one there; for a name that was free there is
none, but where the file system has no second names for a file. An
append has such a moment too, and bytes that another program writes
into the file while segments are added to it may get those after them,
where they make it as long as it was; where not, nothing more is
written. The blocks of a new file are not read again: it has a name of
its own until it is published.

The next writer knows what a killed one left by the lock file, which
has one line while a new file is written and is empty otherwise:

```
aildb writes .aildb-new.<process>.<number> <file>.<time>
```

The last two are, in hexadecimal, the number that the file system gave
the file and when it was made, in nanoseconds since 1970. The next
writer removes the file of that name if it has both, and not one that
someone put there since. Where the system does not say when a file was
made the line is not written, and what a killed writer leaves stays. So
it does where the lock file has anything but such a line, as
`Cargo.lock` has for an index named `Cargo`: that file is locked and is
never written. And so does `<index>.tmp`, which an aildb before 0.5.0
left. Each can be removed when no writer runs.

A writer of a new file keeps beside it, while it writes, what it
would otherwise hold in memory for each record: for a segment with
groups two numbers for each record, in two files, and for `build` what
it read of the records ([usage.md](usage.md#build)), in four. And a writer
of a file of version 2, new or appended to, keeps there the frames of
an attachment of more than 1 MiB until it knows how long they are,
which the header of their block says before them. Their
names are as that of the new file. They are made after the lock is taken, they
are mapped, they are no part of the index and they are not synced. The
system removes them when the writer ends, also when it is killed: on
Linux and macOS such a file loses its name as soon as it is made, and
on Windows it is opened as one that is deleted when it is closed.

## An append

A later `index` appends to the file:

1. What the file has after its root in use, which a writer that was
   interrupted left, is cut off. Where the system does not cut a file
   that a reader has mapped, zeros are written there and synced:
   zeros are no block.
2. The new segments, and the new attachments, are written at the
   end and synced.
3. A root is written after them, and the file is synced again.

A reader takes the last root that is whole
([format.md](format.md#which-root-a-reader-takes)), and a root is
whole only with its CRC-32. So a writer that ends anywhere before the
last byte of the root has changed nothing of the index: the file has
bytes after the root in use, which `check` counts and the next writer
cuts off. Nothing before the old end of the file is ever written
again, so no interruption damages what was published.

A writer may publish more than once: steps 2 and 3 again, with the
lock held all the while. A writer of a new file appends to the file
after its first publication gave it the name. So a long run of
`index` publishes what it has done part by part, and a run that is
ended keeps every part that it published.

An attachment is of the index as a segment is: its block is written
at the end, and the root that names it makes it one. The attachment
that it takes the place of, and one that is taken away, are named by
the roots before and by no later one, and their bytes stay where
they are until a compaction. So the records of a file and the bytes
it keeps of that file change in one root, and a writer that ends
before that root is whole has changed neither: `tests/kill_index.rs`
ends a run of `index` when it has written the bytes of a file and
no root, and the index has the bytes it had. A writer that goes back
to a mark has the attachments it had there.

The segments are synced before the root is written because a search
does not sum the parts of a segment: a root that reached the disk when
the segments it names did not would be taken, and would name bytes
that were never written.

If the sync of step 2 fails the status is 4 and no root is written. If
the sync of step 3 fails the root is in the file and the system did
not confirm that it is on the disk: the status is 6.

A command ends at such a failure. A program that calls the library
may go on with the same writer, and the writer is then as it was
before the call that failed: a segment or a root that was not
written whole, and the root of a new file that did not get its name,
are bytes after the end of what the writer has, which its next write
cuts before it writes there. So a publication that is tried again
writes its root where the index ends. What a publication returns is
where its root ends, which `check` prints as `bytes`. That is the
length of the file, with one exception: where the file cannot be
cut, as on Windows while a reader has it mapped, the bytes after the
end of the writer are made zeros and stay, the file is longer than
what was returned, and a reader counts them as its tail, which is no
fault; the next writer that can cut the file does. The marks of a writer, by which segments
that were added are taken back (`Writer::mark`, `back_to`), hold
until a root is of the index: for a new file, until it has its name.
`tests/store_writer_limit.rs` ends a segment and a root within their
bytes by the limit of the length of a file, and
`tests/store_writer.rs` puts a directory where a new file is to get
its name; `tests/store_writer_uncut.rs` has a file that is not cut,
by a point of the feature `failpoints`.

## A reader while a file changes

A reader maps the file and uses nothing after the root it took. An
append writes after that root, and a cut takes away only what is after
the root in use, so the bytes a reader uses do not change under it. A
reader that started before a publication answers from the index
before it.

`compact` and `build` put another file under the name. On Linux and
macOS a reader keeps the file it mapped. On Windows it keeps it too:
the rename is the one the Rust standard library asks for, which on
NTFS replaces a file that is open and mapped, and the system removes
the old file when its last reader lets go of it.
`tests/cli_compact.rs` has it as a test with two processes, a reader
that has the file mapped while `aildb compact` replaces it twice; it
passed on Windows 11, on NTFS, on 2026-12-06, and the workflow runs
it on the three systems. A file system of Windows that has no such
rename was not tried: a compaction that cannot rename there ends with
status 4 and leaves the index as it was.

## A loss of power

The assumptions are those of a file system that keeps what `fsync`
confirmed:

- After a sync that the system confirmed, the bytes are on the disk.
- A rename within one directory replaces the name in one step, and is
  on the disk once the directory is synced.
- Bytes that were appended and not synced may be there, may be
  missing, or may be other bytes; the length of the file may have
  grown without them. A block of such bytes fails its CRC-32 and the
  reader stops before it.

On macOS `fsync` does not ask the drive to empty its cache; what is
synced there survives a crash of the system and may not survive a loss
of power. On Windows the directory is not synced: NTFS logs a rename
itself.

A disk that loses or changes bytes it confirmed is found by
`aildb check`, which sums every part, and not by a search
([format.md](format.md#integrity-checks)).
