//! Runs the `emf-cli` binary and checks what it leaves behind: the exit
//! code, the files, and which stream carries what.

use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const EXISTING: &[u8] = b"content that existed before the run";

/// Creates an empty directory for one test. The names must be unique: the
/// tests of this file run in parallel.
fn test_dir(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);

    if dir.exists() {
        fs::remove_dir_all(&dir).expect("should remove the last run's files");
    }

    fs::create_dir_all(&dir).expect("should create the test directory");
    dir
}

/// Prepares a run in `dir` that does not inherit the log filter of the
/// environment.
fn emf_cli(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_emf-cli"));
    command.current_dir(dir).args(args).env_remove("RUST_LOG");
    command
}

fn run(dir: &Path, args: &[&str]) -> Output {
    emf_cli(dir, args).output().expect("should start emf-cli")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// Builds an EMF of a header, one rectangle and the end record.
fn valid_emf() -> Vec<u8> {
    let mut data = vec![];
    let mut push = |values: &[u32]| {
        for value in values {
            data.extend_from_slice(&value.to_le_bytes());
        }
    };

    // EMR_HEADER: Type, Size, Bounds, Frame.
    push(&[0x01, 88, 0, 0, 100, 100, 0, 0, 100, 100]);
    // Signature " EMF", Version, Bytes, Records, Handles and Reserved.
    push(&[0x464D_4520, 0x0001_0000, 132, 3, 1]);
    // nDescription, offDescription, nPalEntries, Device, Millimeters.
    push(&[0, 0, 0, 100, 100, 100, 100]);
    // EMR_RECTANGLE
    push(&[0x2B, 24, 10, 10, 50, 50]);
    // EMR_EOF
    push(&[0x0E, 20, 0, 0, 20]);

    data
}

/// Keeps the signature, so the conversion starts and then fails.
fn truncated_emf() -> Vec<u8> {
    let mut data = valid_emf();
    data.truncate(60);
    data
}

#[test]
fn converts_the_input_and_reports_success() {
    let dir = test_dir("converts_the_input_and_reports_success");
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();

    let output = run(&dir, &["-i", "in.emf", "-o", "out.svg"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(stderr(&output).contains("Converted successfully."));

    let svg = fs::read_to_string(dir.join("out.svg")).unwrap();
    assert!(svg.starts_with("<svg"), "{svg}");
    assert!(svg.ends_with("</svg>"), "{svg}");
}

#[test]
fn success_replaces_an_existing_output() {
    let dir = test_dir("success_replaces_an_existing_output");
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();
    // Longer than the SVG, so that a missing truncation would show.
    fs::write(dir.join("out.svg"), EXISTING.repeat(1000)).unwrap();

    let output = run(&dir, &["-i", "in.emf", "-o", "out.svg"]);

    assert!(output.status.success(), "{}", stderr(&output));
    let svg = fs::read_to_string(dir.join("out.svg")).unwrap();
    assert!(svg.ends_with("</svg>"), "{svg}");
}

#[test]
fn failure_leaves_the_output_path_alone() {
    let dir = test_dir("failure_leaves_the_output_path_alone");
    fs::write(dir.join("truncated.emf"), truncated_emf()).unwrap();
    fs::write(dir.join("empty.emf"), []).unwrap();
    fs::write(dir.join("existing.svg"), EXISTING).unwrap();

    for input in ["truncated.emf", "empty.emf", "missing.emf"] {
        let output = run(&dir, &["-i", input, "-o", "existing.svg"]);

        assert_eq!(output.status.code(), Some(1), "{input}");
        assert_eq!(
            fs::read(dir.join("existing.svg")).unwrap(),
            EXISTING,
            "{input}"
        );

        let output = run(&dir, &["-i", input, "-o", "new.svg"]);

        assert_eq!(output.status.code(), Some(1), "{input}");
        assert!(!dir.join("new.svg").exists(), "{input}");
    }
}

#[cfg(unix)]
#[test]
fn failure_keeps_a_link_at_the_output_path() {
    let dir = test_dir("failure_keeps_a_link_at_the_output_path");
    fs::write(dir.join("in.emf"), truncated_emf()).unwrap();
    fs::write(dir.join("target.svg"), EXISTING).unwrap();
    std::os::unix::fs::symlink("target.svg", dir.join("link.svg")).unwrap();

    let output = run(&dir, &["-i", "in.emf", "-o", "link.svg"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(dir.join("link.svg").is_symlink());
    assert_eq!(fs::read(dir.join("target.svg")).unwrap(), EXISTING);
}

/// Lists the names in `dir`, to find temporary files that were left behind.
#[cfg(unix)]
fn names(dir: &Path) -> Vec<String> {
    let mut names = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect::<Vec<_>>();
    names.sort();
    names
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// A file size limit of zero makes every write to a regular file fail.
#[cfg(unix)]
#[test]
fn a_failed_write_keeps_what_existed() {
    let dir = test_dir("a_failed_write_keeps_what_existed");
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();
    fs::write(dir.join("existing.svg"), EXISTING).unwrap();
    fs::write(dir.join("target.svg"), EXISTING).unwrap();
    std::os::unix::fs::symlink("target.svg", dir.join("link.svg")).unwrap();
    let before = names(&dir);

    for path in ["new.svg", "existing.svg", "link.svg"] {
        let output = Command::new("sh")
            .current_dir(&dir)
            .env_remove("RUST_LOG")
            // Ignoring the signal turns the limit into a write error.
            .args(["-c", "trap '' XFSZ; ulimit -f 0; exec \"$@\"", "sh"])
            .args([env!("CARGO_BIN_EXE_emf-cli"), "-i", "in.emf", "-o", path])
            .output()
            .expect("should start the shell");

        assert_eq!(output.status.code(), Some(1), "{path}");
        assert!(
            stderr(&output).contains("File too large"),
            "{path}: {}",
            stderr(&output)
        );
        assert_eq!(names(&dir), before, "{path}");
    }

    assert_eq!(fs::read(dir.join("existing.svg")).unwrap(), EXISTING);
    assert_eq!(fs::read(dir.join("target.svg")).unwrap(), EXISTING);
    assert!(dir.join("link.svg").is_symlink());
}

#[cfg(unix)]
#[test]
fn replacing_keeps_links_and_permissions() {
    use std::os::unix::fs::{PermissionsExt, symlink};

    let dir = test_dir("replacing_keeps_links_and_permissions");
    fs::create_dir(dir.join("sub")).unwrap();
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();
    fs::write(dir.join("sub/target.svg"), EXISTING).unwrap();
    set_mode(&dir.join("sub/target.svg"), 0o640);
    symlink("sub/target.svg", dir.join("link.svg")).unwrap();
    symlink("sub/new.svg", dir.join("dangling.svg")).unwrap();

    for (path, target) in
        [("link.svg", "sub/target.svg"), ("dangling.svg", "sub/new.svg")]
    {
        let output = run(&dir, &["-i", "in.emf", "-o", path]);

        assert!(output.status.success(), "{path}: {}", stderr(&output));
        assert!(dir.join(path).is_symlink(), "{path}");
        let svg = fs::read_to_string(dir.join(target)).unwrap();
        assert!(svg.ends_with("</svg>"), "{path}: {svg}");
    }

    let metadata = fs::metadata(dir.join("sub/target.svg")).unwrap();
    assert_eq!(metadata.permissions().mode() & 0o777, 0o640);
    assert_eq!(names(&dir), ["dangling.svg", "in.emf", "link.svg", "sub"]);
    assert_eq!(names(&dir.join("sub")), ["new.svg", "target.svg"]);
}

#[cfg(unix)]
#[test]
fn a_read_only_output_is_not_replaced() {
    let dir = test_dir("a_read_only_output_is_not_replaced");
    let existing = dir.join("existing.svg");
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();
    fs::write(&existing, EXISTING).unwrap();
    set_mode(&existing, 0o444);

    // Permissions do not bind root.
    if fs::OpenOptions::new().write(true).open(&existing).is_ok() {
        return;
    }

    let output = run(&dir, &["-i", "in.emf", "-o", "existing.svg"]);

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("failed to write existing.svg"),
        "{}",
        stderr(&output)
    );
    assert_eq!(fs::read(&existing).unwrap(), EXISTING);
}

#[cfg(unix)]
#[test]
fn writes_an_existing_output_in_a_read_only_directory() {
    let dir = test_dir("writes_an_existing_output_in_a_read_only_directory");
    let locked = dir.join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();
    fs::write(locked.join("out.svg"), EXISTING).unwrap();
    set_mode(&locked, 0o555);

    let output = run(&dir, &["-i", "in.emf", "-o", "locked/out.svg"]);

    // The next run could not clean up otherwise.
    set_mode(&locked, 0o755);

    assert!(output.status.success(), "{}", stderr(&output));
    let svg = fs::read_to_string(locked.join("out.svg")).unwrap();
    assert!(svg.ends_with("</svg>"), "{svg}");
}

#[test]
fn rejects_the_input_file_as_output() {
    let dir = test_dir("rejects_the_input_file_as_output");
    let input = dir.join("in.emf");
    let absolute = input.to_str().expect("should be valid UTF-8");
    fs::create_dir(dir.join("sub")).unwrap();
    fs::write(&input, valid_emf()).unwrap();

    for path in ["in.emf", "./in.emf", "sub/../in.emf", absolute] {
        let output = run(&dir, &["-i", "in.emf", "-o", path]);

        assert_eq!(output.status.code(), Some(1), "{path}");
        assert!(
            stderr(&output).contains("must be different files"),
            "{path}: {}",
            stderr(&output)
        );
        assert_eq!(fs::read(&input).unwrap(), valid_emf(), "{path}");
    }
}

#[cfg(unix)]
#[test]
fn rejects_a_link_to_the_input_file_as_output() {
    let dir = test_dir("rejects_a_link_to_the_input_file_as_output");
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();
    std::os::unix::fs::symlink("in.emf", dir.join("symbolic.svg")).unwrap();
    fs::hard_link(dir.join("in.emf"), dir.join("hard.svg")).unwrap();

    for path in ["symbolic.svg", "hard.svg"] {
        let output = run(&dir, &["-i", "in.emf", "-o", path]);

        assert_eq!(output.status.code(), Some(1), "{path}");
        assert!(dir.join(path).exists(), "{path}");
        assert_eq!(
            fs::read(dir.join("in.emf")).unwrap(),
            valid_emf(),
            "{path}"
        );
    }
}

/// The path says nothing about the file behind it, only the opened input does.
#[cfg(unix)]
#[test]
fn rejects_the_file_behind_stdin_as_output() {
    let dir = test_dir("rejects_the_file_behind_stdin_as_output");
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();

    let output = emf_cli(&dir, &["-i", "/dev/stdin", "-o", "in.emf"])
        .stdin(fs::File::open(dir.join("in.emf")).unwrap())
        .output()
        .expect("should start emf-cli");

    assert_eq!(output.status.code(), Some(1));
    assert!(
        stderr(&output).contains("must be different files"),
        "{}",
        stderr(&output)
    );
    assert_eq!(fs::read(dir.join("in.emf")).unwrap(), valid_emf());
}

/// Nothing can be lost there, so the check must not get in the way.
#[cfg(unix)]
#[test]
fn accepts_the_same_device_as_input_and_output() {
    let dir = test_dir("accepts_the_same_device_as_input_and_output");

    let output = run(&dir, &["-i", "/dev/null", "-o", "/dev/null"]);

    // The input is empty, so the conversion itself fails.
    assert_eq!(output.status.code(), Some(1));
    assert!(
        !stderr(&output).contains("must be different files"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn writes_to_the_default_output() {
    let dir = test_dir("writes_to_the_default_output");
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();

    let output = run(&dir, &["-i", "in.emf"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(dir.join("output.svg").exists());
}

/// `--quiet` leaves nothing but the error itself to tell what went wrong.
#[test]
fn errors_name_the_file_that_failed() {
    let dir = test_dir("errors_name_the_file_that_failed");
    fs::create_dir(dir.join("directory")).unwrap();
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();

    for (input, path, expected) in [
        ("missing.emf", "out.svg", "failed to read missing.emf"),
        ("in.emf", "missing/out.svg", "failed to create missing/out.svg"),
        ("in.emf", "directory", "failed to create directory"),
    ] {
        let output = run(&dir, &["-i", input, "-o", path, "--quiet"]);

        assert_eq!(output.status.code(), Some(1), "{expected}");
        assert!(
            stderr(&output).contains(expected),
            "{expected}: {}",
            stderr(&output)
        );
    }
}

/// Runs with file names that are not valid UTF-8.
#[cfg(unix)]
fn run_with_non_utf8_names(dir: &Path) -> Output {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    emf_cli(dir, &[])
        .arg("-i")
        .arg(OsStr::from_bytes(b"in-\xFF.emf"))
        .arg("-o")
        .arg(OsStr::from_bytes(b"out-\xFF.svg"))
        .output()
        .expect("should start emf-cli")
}

#[cfg(unix)]
#[test]
fn errors_name_a_file_whose_name_is_not_utf8() {
    let dir = test_dir("errors_name_a_file_whose_name_is_not_utf8");

    let expected =
        format!("failed to read in-{}.emf", char::REPLACEMENT_CHARACTER);

    let output = run_with_non_utf8_names(&dir);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(stderr(&output).contains(&expected), "{}", stderr(&output));
}

/// Limited to Linux because the file system of macOS refuses such names.
#[cfg(target_os = "linux")]
#[test]
fn converts_files_whose_names_are_not_utf8() {
    use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

    let dir = test_dir("converts_files_whose_names_are_not_utf8");
    let svg = dir.join(OsStr::from_bytes(b"out-\xFF.svg"));
    fs::write(dir.join(OsStr::from_bytes(b"in-\xFF.emf")), valid_emf())
        .unwrap();

    // The first run creates the output, the second one replaces it.
    for _ in 0..2 {
        let output = run_with_non_utf8_names(&dir);

        assert!(output.status.success(), "{}", stderr(&output));
        assert!(fs::read_to_string(&svg).unwrap().ends_with("</svg>"));
    }
}

/// As in `emf-cli --verbose ... 2>&1 | head -1`.
#[test]
fn converts_although_nobody_reads_the_log() {
    let dir = test_dir("converts_although_nobody_reads_the_log");
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();

    for (flags, path) in [
        (&[][..], "default.svg"),
        (&["--quiet"], "quiet.svg"),
        (&["--verbose"], "verbose.svg"),
    ] {
        let (reader, writer) = std::io::pipe().expect("should create a pipe");
        drop(reader);

        let args = [&["-i", "in.emf", "-o", path], flags].concat();
        let status = emf_cli(&dir, &args)
            .stderr(writer)
            .status()
            .expect("should start emf-cli");

        assert!(status.success(), "{flags:?}: {status}");
        assert!(dir.join(path).exists(), "{flags:?}");
    }
}

/// Stdout stays free of logs at every level, so that `--output /dev/stdout`
/// yields nothing but the SVG. That path itself is not used here: sandboxes
/// may forbid opening it.
#[test]
fn the_flags_select_what_is_logged_to_stderr() {
    let dir = test_dir("the_flags_select_what_is_logged_to_stderr");
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();

    for (flags, info, debug) in [
        (&[][..], true, false),
        (&["--quiet"], false, false),
        (&["--verbose"], true, true),
    ] {
        let args = [&["-i", "in.emf", "-o", "out.svg"], flags].concat();
        let output = run(&dir, &args);
        let log = stderr(&output);

        assert!(output.status.success(), "{flags:?}: {log}");
        assert_eq!(log.contains(" INFO "), info, "{flags:?}: {log}");
        assert_eq!(log.contains(" DEBUG "), debug, "{flags:?}: {log}");
        assert!(output.stdout.is_empty(), "{flags:?}");
    }
}

#[test]
fn rejects_quiet_together_with_verbose() {
    let dir = test_dir("rejects_quiet_together_with_verbose");
    fs::write(dir.join("in.emf"), valid_emf()).unwrap();

    let output =
        run(&dir, &["-i", "in.emf", "-o", "out.svg", "--quiet", "--verbose"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("cannot be used with"));
    assert!(!dir.join("out.svg").exists());
}

#[test]
fn errors_are_logged_whatever_the_environment_filters() {
    let dir = test_dir("errors_are_logged_whatever_the_environment_filters");

    for filter in ["", "other=info", "other=off"] {
        for flags in [&[][..], &["--quiet"], &["--verbose"]] {
            let args =
                [&["-i", "missing.emf", "-o", "out.svg"], flags].concat();
            let output = emf_cli(&dir, &args)
                .env("RUST_LOG", filter)
                .output()
                .expect("should start emf-cli");

            assert_eq!(output.status.code(), Some(1), "{filter} {flags:?}");
            assert!(
                stderr(&output).contains(" ERROR "),
                "{filter} {flags:?}: {}",
                stderr(&output)
            );
        }
    }
}
