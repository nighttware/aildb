//! `aildb original`: the bytes that the index of a directory keeps
//! of a file, written to a file, also when the index was moved and
//! the directory is gone, and what is said of a file it keeps no
//! bytes of. The engine is the one of the tests, so the file is
//! compiled with the feature `fake-embedder`.
#![cfg(feature = "fake-embedder")]

mod common;

use std::ffi::OsStr;
use std::path::Path;

use aildb::index::{NotKept, Options, Original, original, run};
use aildb::store::{Index, Writer};
use common::{Ran, aildb, aildb_env, docx_file, docx_p, png_head, xlsx_file};
use sha2::{Digest, Sha256};

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn index(dir: &Path, args: &[&str]) -> Ran {
    let mut all: Vec<&OsStr> = vec!["index".as_ref(), dir.as_os_str()];
    all.extend(args.iter().map(OsStr::new));
    aildb_env(
        &all,
        &[(
            "GIT_CEILING_DIRECTORIES",
            dir.parent().unwrap().to_str().unwrap(),
        )],
    )
}

fn get(file: &Path, path: &str, to: &Path) -> Ran {
    aildb(&[
        "original".as_ref(),
        file.as_os_str(),
        path.as_ref(),
        "-o".as_ref(),
        to.as_os_str(),
    ])
}

#[test]
fn the_bytes_of_a_file_after_the_index_moved_and_the_directory_went() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(dir.join("books")).unwrap();
    let workbook = xlsx_file(&[("S", &[(1, 0, "name"), (2, 0, "zebra")])]);
    let document = docx_file(&docx_p("a paragraph of the document"));
    let text: String = (0..500).map(|i| format!("line {i} of a text\n")).collect();
    let files: [(&str, &[u8]); 3] = [
        ("books/2026 é.xlsx", &workbook),
        ("report.docx", &document),
        ("notes.txt", text.as_bytes()),
    ];
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).unwrap();
    }
    assert_eq!(index(&dir, &["-m", "fake:8"]).code, Some(0));
    let out = top.path().join("out");
    std::fs::create_dir(&out).unwrap();

    // by the directory, with its files there
    let before: Vec<String> = files
        .iter()
        .map(|(name, bytes)| {
            let to = out.join("before");
            let r = get(&dir, name, &to);
            assert_eq!((r.code, r.err.as_str()), (Some(0), ""), "{name}");
            let line: serde_json::Value = serde_json::from_str(&r.out).unwrap();
            assert_eq!(line["path"], *name);
            assert_eq!(line["bytes"], bytes.len());
            assert_eq!(std::fs::read(&to).unwrap(), *bytes, "{name}");
            let sum = sha256(&std::fs::read(&to).unwrap());
            assert_eq!(line["sha256"], sum.as_str());
            // the sum of the file as the directory has it
            assert_eq!(sum, sha256(&std::fs::read(dir.join(name)).unwrap()));
            sum
        })
        .collect();

    // the index moved, alone, and the directory removed
    let moved = top.path().join("elsewhere").join("kept.aildb");
    std::fs::create_dir(moved.parent().unwrap()).unwrap();
    std::fs::rename(dir.join(".aildb"), &moved).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    for ((name, bytes), sum) in files.iter().zip(&before) {
        let to = out.join("after");
        let r = get(&moved, name, &to);
        assert_eq!((r.code, r.err.as_str()), (Some(0), ""), "{name}");
        let line: serde_json::Value = serde_json::from_str(&r.out).unwrap();
        assert_eq!(line["sha256"], sum.as_str());
        assert_eq!(sha256(&std::fs::read(&to).unwrap()), *sum, "{name}");
        assert_eq!(std::fs::read(&to).unwrap(), *bytes);
    }
    // a file that was there is written over, whole
    let to = out.join("over");
    std::fs::write(&to, vec![b'x'; 100_000]).unwrap();
    assert_eq!(get(&moved, "report.docx", &to).code, Some(0));
    assert_eq!(std::fs::read(&to).unwrap(), document);

    // what is not written: over the index, and where no file can be
    let r = get(&moved, "report.docx", &moved);
    assert_eq!(r.code, Some(2), "{}", r.err);
    assert!(r.err.contains("is the index"), "{}", r.err);
    Index::open(&moved).unwrap().verify().unwrap();
    let r = get(&moved, "report.docx", &out.join("none").join("x"));
    assert_eq!(r.code, Some(4), "{}", r.err);
    // the command needs the file to write
    let r = aildb(&[
        "original".as_ref(),
        moved.as_os_str(),
        "report.docx".as_ref(),
    ]);
    assert_eq!(r.code, Some(2));
}

#[test]
fn what_is_said_of_a_file_the_index_keeps_no_bytes_of() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.txt"), b"a zebra has stripes\n").unwrap();
    std::fs::write(dir.join("b.txt"), b"a hammer drives a nail\n").unwrap();
    std::fs::write(dir.join("picture.png"), png_head(640, 480)).unwrap();
    assert_eq!(index(&dir, &["-m", "fake:8"]).code, Some(0));
    let to = top.path().join("out");
    let file = dir.join(".aildb");
    let says = |path: &str, why: &str| {
        let r = get(&dir, path, &to);
        assert_eq!(r.code, Some(3), "{path}: {}", r.err);
        assert_eq!(r.out, "");
        assert_eq!(
            r.err,
            format!(
                "aildb: {} keeps no original of {path}: {why}\n",
                file.display()
            )
        );
        // nothing was written
        assert!(!to.exists(), "{path}");
    };
    says("c.txt", "the index has no file of that path");
    says("./a.txt", "the index has no file of that path");
    says(
        "picture.png",
        "the file gave no record, and the bytes of such a file are not kept",
    );
    let index_of = || Index::open(&file).unwrap();
    assert_eq!(
        original(&index_of(), "a.txt")
            .unwrap()
            .bytes()
            .unwrap()
            .unwrap(),
        &b"a zebra has stripes\n"[..]
    );
    assert_eq!(
        original(&index_of(), "c.txt").unwrap(),
        Original::NotKept(NotKept::NoFile)
    );

    // an index that has the records of a file and not its bytes, as
    // one that an aildb before 0.4.0 made
    let mut w = Writer::append(&file).unwrap();
    assert!(w.detach("a.txt"));
    // and one that has bytes the file had before, as a run of such
    // an aildb leaves it
    let old = b"a hammer drove a nail\n";
    w.attach("b.txt", old.len() as u64, &mut &old[..]).unwrap();
    // with the rules of its list
    let manifest = aildb::index::state::MANIFEST;
    let mut v: serde_json::Value = serde_json::from_slice(&w.sections()[manifest]).unwrap();
    v["rules"] = serde_json::json!(2);
    w.sections()
        .insert(manifest.to_string(), v.to_string().into_bytes());
    w.publish().unwrap();
    drop(w);
    let not_yet =
        "the index has its records and not its bytes, which the next run of aildb index keeps";
    says("a.txt", not_yet);
    says("b.txt", not_yet);
    assert_eq!(
        original(&index_of(), "b.txt").unwrap(),
        Original::NotKept(NotKept::NotYet)
    );
    // the next run keeps them
    let r = index(&dir, &[]);
    assert_eq!(r.code, Some(0), "{}", r.err);
    for (path, bytes) in [
        ("a.txt", &b"a zebra has stripes\n"[..]),
        ("b.txt", b"a hammer drives a nail\n"),
    ] {
        let r = get(&dir, path, &to);
        assert_eq!(r.code, Some(0), "{}", r.err);
        assert_eq!(std::fs::read(&to).unwrap(), bytes);
        std::fs::remove_file(&to).unwrap();
    }

    // bytes that are not those the root has the sum of are an error
    let at = index_of().attachments()["a.txt"].offset as usize + 32;
    let mut bytes = std::fs::read(&file).unwrap();
    assert_eq!(&bytes[at..at + 7], b"a zebra");
    bytes[at + 2] = b'Z';
    let spoiled = top.path().join("spoiled");
    std::fs::write(&spoiled, bytes).unwrap();
    let r = get(&spoiled, "a.txt", &to);
    assert_eq!(r.code, Some(3));
    assert!(r.err.contains("another CRC-32"), "{}", r.err);
    assert!(!to.exists());

    // an index made to keep nothing
    assert_eq!(index(&dir, &["--store", "off"]).code, Some(0));
    says("a.txt", "the index was made with --store off");
    assert_eq!(
        original(&index_of(), "picture.png").unwrap(),
        Original::NotKept(NotKept::StoreOff)
    );

    // a file that is no index of a directory, and one that is none
    let mut made = common::Maker::new();
    made.segment("a", 2, false).root();
    let plain = made.write(top.path(), "plain");
    let r = get(&plain, "a.txt", &to);
    assert_eq!(r.code, Some(3));
    assert!(r.err.contains("is no index of a directory"), "{}", r.err);
    assert_eq!(get(&top.path().join("none"), "a.txt", &to).code, Some(4));
    assert!(!to.exists());
    // the library, for a directory that was never run
    let options = Options::default();
    let empty = top.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    assert!(run(&empty, &options, &mut |_| {}).is_err());
}

/// Another name of the file of the index is the index: nothing is
/// written through it, whatever its path says.
#[cfg(any(unix, windows))]
#[test]
fn a_hard_link_to_the_index_is_not_written() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("doc.txt"), b"a zebra has stripes\n").unwrap();
    assert_eq!(index(&dir, &["-m", "fake:16"]).code, Some(0));
    let file = dir.join(".aildb");
    let before = std::fs::read(&file).unwrap();
    // a second name of the same file, in another directory
    let link = top.path().join("link");
    std::fs::hard_link(&file, &link).unwrap();
    for named in [&dir, &file, &link] {
        let r = get(named, "doc.txt", &link);
        assert_eq!(r.code, Some(2), "{}", r.err);
        assert_eq!(r.out, "");
        assert!(r.err.contains("is the index"), "{}", r.err);
        // the index is as it was, byte for byte, under both names
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(std::fs::read(&link).unwrap(), before);
        let check = common::on("check", &file);
        assert_eq!(check.code, Some(0), "{}", check.err);
    }
    // and the other way: the index by its link, written to its name
    let r = get(&link, "doc.txt", &file);
    assert_eq!(r.code, Some(2), "{}", r.err);
    assert_eq!(std::fs::read(&file).unwrap(), before);
    // no file was left beside either
    let names = |at: &Path| {
        let mut names: Vec<_> = std::fs::read_dir(at)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    assert_eq!(names(top.path()), ["d", "link"]);
    assert_eq!(names(&dir), [".aildb", ".aildb.lock", "doc.txt"]);
    // a file that is not the index is written
    let to = top.path().join("out");
    assert_eq!(get(&link, "doc.txt", &to).code, Some(0));
    assert_eq!(std::fs::read(&to).unwrap(), b"a zebra has stripes\n");
}

/// The line of the command is printed when the file has its name:
/// a command that cannot print it ends with an error of I/O, as one
/// that cannot write the file does, and says which of the two it
/// is. The output is the device of Linux that takes no byte.
#[cfg(target_os = "linux")]
#[test]
fn a_line_that_is_not_printed_is_said_of_a_file_that_is_written() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("doc.txt"), b"a zebra has stripes\n").unwrap();
    assert_eq!(index(&dir, &["-m", "fake:16"]).code, Some(0));
    let to = top.path().join("out.txt");
    std::fs::write(&to, b"prior contents").unwrap();
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .unwrap();
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_aildb"))
        .args([
            "original".as_ref(),
            dir.as_os_str(),
            "doc.txt".as_ref(),
            "-o".as_ref(),
            to.as_os_str(),
        ])
        .env_remove("AILDB_DEVICE")
        .stdout(full)
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(4));
    let err = String::from_utf8(o.stderr).unwrap();
    let start = format!(
        "aildb: {} is written, and the line that says so cannot be printed: ",
        to.display()
    );
    assert!(err.starts_with(&start), "{err}");
    assert_eq!(err.lines().count(), 1, "{err}");
    // the file is the new one, whole, and nothing is beside it
    assert_eq!(std::fs::read(&to).unwrap(), b"a zebra has stripes\n");
    assert_eq!(names(top.path()), ["d", "out.txt"]);
    // a file that is not written is said in other words
    let r = get(&dir, "doc.txt", &top.path().join("none").join("x"));
    assert_eq!(r.code, Some(4));
    assert!(r.err.starts_with("aildb: cannot write "), "{}", r.err);
}

/// `aildb original FILE PATH -o TO` in a process that has at most
/// `most` files open at a time, the three it starts with among them.
#[cfg(unix)]
fn get_with_files(file: &Path, path: &str, to: &Path, most: u64) -> Ran {
    use std::os::unix::process::CommandExt;
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_aildb"));
    command
        .args([
            "original".as_ref(),
            file.as_os_str(),
            path.as_ref(),
            "-o".as_ref(),
            to.as_os_str(),
        ])
        .env_remove("AILDB_DEVICE");
    // what is run between the fork and the exec is of the child
    // alone, and is calls of the system that a handler of a signal
    // may make: they change what the system keeps for that process
    // and touch no memory but a value of the stack. A file that the
    // process of the test was given open, and that an exec would
    // not close, is closed, so that the command starts with its
    // three and the limit counts what it opens itself
    unsafe {
        command.pre_exec(move || {
            for fd in 3..256 {
                let flags = libc::fcntl(fd, libc::F_GETFD);
                if flags != -1 && flags & libc::FD_CLOEXEC == 0 {
                    libc::close(fd);
                }
            }
            let mut now = std::mem::zeroed::<libc::rlimit>();
            if libc::getrlimit(libc::RLIMIT_NOFILE, &mut now) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            now.rlim_cur = (most as libc::rlim_t).min(now.rlim_max);
            if libc::setrlimit(libc::RLIMIT_NOFILE, &now) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let o = command.output().unwrap();
    Ran {
        code: o.status.code(),
        out: String::from_utf8(o.stdout).unwrap(),
        err: String::from_utf8(o.stderr).unwrap(),
    }
}

/// Whether the file to write is the index is the system's to say,
/// and a system that does not say it has not said that it is
/// another: the two are opened to be compared, and a process that
/// may open one file and no second writes nothing. With room for
/// both, the same command is refused as the index is.
#[cfg(unix)]
#[test]
fn an_index_that_cannot_be_told_from_the_file_is_not_written() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let text = "a zebra has stripes\n".repeat(600);
    std::fs::write(dir.join("doc.txt"), &text).unwrap();
    assert_eq!(index(&dir, &["-m", "fake:16"]).code, Some(0));
    let before = std::fs::read(dir.join(".aildb")).unwrap();
    for (most, code, says) in [
        (5, 2, "is the index, and no file to write an original to\n"),
        (4, 4, "is the index: "),
    ] {
        // a copy of the index for each, named as the index and as
        // the file to write
        let copy = top.path().join(format!("copy-{most}"));
        std::fs::write(&copy, &before).unwrap();
        let r = get_with_files(&copy, "doc.txt", &copy, most);
        assert_eq!(r.code, Some(code), "{most}: {}", r.err);
        assert_eq!(r.out, "", "{most}");
        let start = match code {
            2 => format!("aildb: {} ", copy.display()),
            _ => format!("aildb: cannot tell whether {} ", copy.display()),
        };
        assert!(r.err.starts_with(&start), "{most}: {}", r.err);
        assert!(r.err.contains(says), "{most}: {}", r.err);
        // the index is as it was, byte for byte, and one still
        assert_eq!(std::fs::read(&copy).unwrap(), before, "{most}");
        let check = common::on("check", &copy);
        assert_eq!(check.code, Some(0), "{most}: {}", check.err);
    }
    // and no file was left beside them
    assert_eq!(names(top.path()), ["copy-4", "copy-5", "d"]);
    // the limit is what refused the second: the command writes the
    // file with it when the file is another
    let to = top.path().join("out");
    let r = get_with_files(&top.path().join("copy-4"), "doc.txt", &to, 4);
    assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
    assert_eq!(std::fs::read(&to).unwrap(), text.as_bytes());
}

/// `aildb original FILE PATH -o TO` in a process that writes no file
/// beyond `most` bytes: a write that would go further is ended with
/// an error where it is, and not with the signal that ends the
/// process.
#[cfg(unix)]
fn get_within(file: &Path, path: &str, to: &Path, most: u64) -> Ran {
    use std::os::unix::process::CommandExt;
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_aildb"));
    command
        .args([
            "original".as_ref(),
            file.as_os_str(),
            path.as_ref(),
            "-o".as_ref(),
            to.as_os_str(),
        ])
        .env_remove("AILDB_DEVICE");
    // what is run between the fork and the exec is of the child
    // alone, and is three calls of the system that a handler of a
    // signal may make: they change what the system keeps for that
    // process and touch no memory but a value of the stack. A signal
    // that is ignored is ignored still after the exec
    unsafe {
        command.pre_exec(move || {
            if libc::signal(libc::SIGXFSZ, libc::SIG_IGN) == libc::SIG_ERR {
                return Err(std::io::Error::last_os_error());
            }
            let mut now = std::mem::zeroed::<libc::rlimit>();
            if libc::getrlimit(libc::RLIMIT_FSIZE, &mut now) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            now.rlim_cur = (most as libc::rlim_t).min(now.rlim_max);
            if libc::setrlimit(libc::RLIMIT_FSIZE, &now) != 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let o = command.output().unwrap();
    Ran {
        code: o.status.code(),
        out: String::from_utf8(o.stdout).unwrap(),
        err: String::from_utf8(o.stderr).unwrap(),
    }
}

/// The names of the files of a directory, in their order.
#[cfg(unix)]
fn names(at: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(at)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// A file that is not there is made behind as many symbolic links
/// as the system follows in one path, and behind one more nothing
/// is made. The test is of Linux, which follows 40: another system
/// follows fewer, and refuses the chains that are written here.
#[cfg(target_os = "linux")]
#[test]
fn a_file_is_made_behind_as_many_links_as_the_system_follows() {
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let text = "review data\n".repeat(1024);
    std::fs::write(dir.join("doc.txt"), &text).unwrap();
    assert_eq!(index(&dir, &["-m", "fake:16"]).code, Some(0));
    // a directory of links, each named for its place and naming the
    // next, and the last naming a file that is not there
    let chain = |name: String, links: usize| {
        let out = top.path().join(name);
        std::fs::create_dir(&out).unwrap();
        for n in 0..links {
            std::os::unix::fs::symlink((n + 1).to_string(), out.join(n.to_string())).unwrap();
        }
        out
    };
    for (links, made) in [(39, true), (40, true), (41, false)] {
        // what the system does of a file that is made through them
        let system = chain(format!("system{links}"), links);
        assert_eq!(
            std::fs::File::create(system.join("0")).is_ok(),
            made,
            "{links}"
        );
        // and the command does the same
        let out = chain(format!("chain{links}"), links);
        let end = out.join(links.to_string());
        let r = get(&dir, "doc.txt", &out.join("0"));
        if made {
            assert_eq!((r.code, r.err.as_str()), (Some(0), ""), "{links}");
            assert_eq!(std::fs::read(&end).unwrap(), text.as_bytes(), "{links}");
        } else {
            assert_eq!(r.code, Some(4), "{links}: {}", r.err);
            assert_eq!(r.out, "", "{links}");
            assert!(std::fs::symlink_metadata(&end).is_err(), "{links}");
        }
        // the links are as they were, and the directory has them
        // and the file that was made, and no other
        for n in 0..links {
            assert_eq!(
                std::fs::read_link(out.join(n.to_string())).unwrap(),
                Path::new(&(n + 1).to_string()),
                "{links}"
            );
        }
        assert_eq!(names(&out).len(), links + usize::from(made), "{links}");
    }
}

/// A write that is not whole leaves the file that was there as it
/// was, and none where none was. The write is ended by the limit of
/// the length of a file, which is set for the command alone.
#[cfg(unix)]
#[test]
fn a_write_that_fails_leaves_what_was_there() {
    use std::os::unix::fs::PermissionsExt;
    let top = tempfile::tempdir().unwrap();
    let dir = top.path().join("d");
    std::fs::create_dir_all(&dir).unwrap();
    let text = "review data\n".repeat(1024);
    std::fs::write(dir.join("doc.txt"), &text).unwrap();
    assert_eq!(index(&dir, &["-m", "fake:16"]).code, Some(0));
    let out = top.path().join("out");
    std::fs::create_dir(&out).unwrap();
    let to = out.join("out.txt");

    // a file that was there, with a mode of its own
    std::fs::write(&to, b"prior contents").unwrap();
    std::fs::set_permissions(&to, std::fs::Permissions::from_mode(0o640)).unwrap();
    let r = get_within(&dir, "doc.txt", &to, 1024);
    assert_eq!(r.code, Some(4), "{}", r.err);
    assert_eq!(r.out, "");
    assert!(
        r.err
            .starts_with(&format!("aildb: cannot write {}: ", to.display())),
        "{}",
        r.err
    );
    assert_eq!(std::fs::read(&to).unwrap(), b"prior contents");
    // and nothing beside it
    assert_eq!(names(&out), ["out.txt"]);

    // no file where none was
    std::fs::remove_file(&to).unwrap();
    let r = get_within(&dir, "doc.txt", &to, 1024);
    assert_eq!(r.code, Some(4), "{}", r.err);
    assert_eq!(r.out, "");
    assert_eq!(names(&out), [""; 0]);

    // through a symbolic link: the file it names is as it was, and
    // the link is one still
    let named = out.join("named.txt");
    std::fs::write(&named, b"prior contents").unwrap();
    std::os::unix::fs::symlink("named.txt", &to).unwrap();
    assert_eq!(get_within(&dir, "doc.txt", &to, 1024).code, Some(4));
    assert_eq!(std::fs::read(&named).unwrap(), b"prior contents");
    assert_eq!(names(&out), ["named.txt", "out.txt"]);

    // the limit is what ended them: with room for the bytes the
    // file is written whole, where the link names it and with the
    // mode it had
    std::fs::set_permissions(&named, std::fs::Permissions::from_mode(0o640)).unwrap();
    let r = get_within(&dir, "doc.txt", &to, 1 << 20);
    assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
    assert_eq!(std::fs::read(&named).unwrap(), text.as_bytes());
    assert!(std::fs::symlink_metadata(&to).unwrap().is_symlink());
    let mode = std::fs::metadata(&named).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o640);
    assert_eq!(names(&out), ["named.txt", "out.txt"]);

    // through a symbolic link to a file that is not there: none is
    // made of a write that fails, beside the link or elsewhere
    let absent = out.join("absent.txt");
    let through = out.join("through.txt");
    std::os::unix::fs::symlink("absent.txt", &through).unwrap();
    let r = get_within(&dir, "doc.txt", &through, 1024);
    assert_eq!(r.code, Some(4), "{}", r.err);
    assert_eq!(r.out, "");
    assert!(
        r.err
            .starts_with(&format!("aildb: cannot write {}: ", through.display())),
        "{}",
        r.err
    );
    assert!(!absent.exists());
    assert!(std::fs::symlink_metadata(&through).unwrap().is_symlink());
    assert_eq!(names(&out), ["named.txt", "out.txt", "through.txt"]);
    // and with room for the bytes the file is made where the link
    // names it, whole, and the link is one still
    let r = get_within(&dir, "doc.txt", &through, 1 << 20);
    assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
    assert_eq!(std::fs::read(&absent).unwrap(), text.as_bytes());
    assert!(std::fs::symlink_metadata(&through).unwrap().is_symlink());
    assert_eq!(
        std::fs::read_link(&through).unwrap(),
        Path::new("absent.txt")
    );
    assert_eq!(
        names(&out),
        ["absent.txt", "named.txt", "out.txt", "through.txt"]
    );
    std::fs::remove_file(&absent).unwrap();
    std::fs::remove_file(&through).unwrap();

    // a link that names a link, in another directory, that names a
    // file that is not there: the file is made where the last says
    let far = top.path().join("far");
    std::fs::create_dir(&far).unwrap();
    std::os::unix::fs::symlink("made.txt", far.join("second")).unwrap();
    std::os::unix::fs::symlink("../far/second", &through).unwrap();
    assert_eq!(get_within(&dir, "doc.txt", &through, 1024).code, Some(4));
    assert_eq!(names(&far), ["second"]);
    let r = get(&dir, "doc.txt", &through);
    assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
    assert_eq!(
        std::fs::read(far.join("made.txt")).unwrap(),
        text.as_bytes()
    );
    assert_eq!(names(&far), ["made.txt", "second"]);
    assert_eq!(names(&out), ["named.txt", "out.txt", "through.txt"]);
    std::fs::remove_file(&through).unwrap();

    // links whose file cannot be found are left as they are, and
    // nothing is made: one in a directory that is not there, and
    // two that name each other
    std::os::unix::fs::symlink("none/absent.txt", &through).unwrap();
    let r = get(&dir, "doc.txt", &through);
    assert_eq!(r.code, Some(4), "{}", r.err);
    assert_eq!(names(&out), ["named.txt", "out.txt", "through.txt"]);
    std::fs::remove_file(&through).unwrap();
    std::os::unix::fs::symlink("back.txt", &through).unwrap();
    std::os::unix::fs::symlink("through.txt", out.join("back.txt")).unwrap();
    let r = get(&dir, "doc.txt", &through);
    assert_eq!(r.code, Some(4), "{}", r.err);
    assert_eq!(r.out, "");
    for (link, to) in [
        (&through, "back.txt"),
        (&out.join("back.txt"), "through.txt"),
    ] {
        assert_eq!(std::fs::read_link(link).unwrap(), Path::new(to));
    }
    assert_eq!(
        names(&out),
        ["back.txt", "named.txt", "out.txt", "through.txt"]
    );
    std::fs::remove_file(&through).unwrap();
    std::fs::remove_file(out.join("back.txt")).unwrap();

    // what is no regular file is written where it is, and stays
    // what it was: a pipe with a name, which is read here while the
    // command writes it. A pipe holds so many bytes and no more, and
    // the command waits in its write when the pipe is full, so one
    // that is read only when the command has ended is never read
    let pipe = out.join("pipe");
    let c = std::ffi::CString::new(pipe.as_os_str().as_encoded_bytes()).unwrap();
    // the call reads the path, which ends with a zero
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o600) }, 0);
    // the open of each end waits for the other, so the two are
    // opened at once. The end for writing that the test keeps has
    // the reader wait for the command, where it would otherwise
    // read the end of a pipe that nothing has open yet, and has it
    // read that end when the command is gone, whatever it did
    let reader = {
        let pipe = pipe.clone();
        std::thread::spawn(move || std::fs::read(pipe).unwrap())
    };
    let keep = std::fs::OpenOptions::new().write(true).open(&pipe).unwrap();
    // the pipe is asked to hold a page of 4096 bytes where the
    // system lets one be made smaller, and the system says what it
    // holds then, which is a page of its own at least. Elsewhere a
    // pipe is taken to hold 65536 bytes at most, as one of macOS
    #[cfg(target_os = "linux")]
    let room = {
        use std::os::fd::AsRawFd;
        // the call changes the pipe of a file that is open here
        let room = unsafe { libc::fcntl(keep.as_raw_fd(), libc::F_SETPIPE_SZ, 4096) };
        assert!(room > 0, "{room}");
        room as usize
    };
    #[cfg(not(target_os = "linux"))]
    let room = 65536;
    // a file of more than twice the bytes that the pipe holds, so
    // the command ends only if the pipe is read while it writes
    let long = "review data\n".repeat(2 * room / 12 + 1);
    assert!(long.len() > 2 * room, "{room}");
    std::fs::write(dir.join("long.txt"), &long).unwrap();
    assert_eq!(index(&dir, &[]).code, Some(0));
    let r = get(&dir, "long.txt", &pipe);
    drop(keep);
    let got = reader.join().unwrap();
    assert_eq!((r.code, r.err.as_str()), (Some(0), ""));
    assert_eq!(got.len(), long.len());
    assert!(got == long.as_bytes());
    use std::os::unix::fs::FileTypeExt;
    assert!(std::fs::metadata(&pipe).unwrap().file_type().is_fifo());
    assert_eq!(names(&out), ["named.txt", "out.txt", "pipe"]);
}
