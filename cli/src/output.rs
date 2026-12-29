//! Writes the converted SVG without risking what the output path held before.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Write},
    path::{Path, PathBuf},
};

/// How many names are tried for the temporary file. Names can be taken by
/// files that killed runs left behind.
const MAX_TEMPORARY_NAMES: u32 = 100;

/// Paths that lead to a file which another process, such as the shell that
/// redirected the output, holds open and may go on writing to.
const OPEN_FILE_PATHS: [&str; 4] =
    ["/dev/stdout", "/dev/stderr", "/dev/fd", "/proc"];

/// Writes `content` to `output`.
///
/// An existing regular file is replaced in one step after everything has been
/// written, so a failed write leaves it as it was. The exception is a file in
/// a directory that takes no new files, which is overwritten after a warning.
/// Anything else, such as a device or a new file, is written directly.
pub fn write(output: &Path, content: &[u8]) -> Result<(), String> {
    if !is_replaceable(output) {
        return write_directly(output, content);
    }

    let write_error =
        |err: io::Error| format!("failed to write {}: {err}", output.display());

    // Replacing a file takes no permission on the file itself, so a read-only
    // one has to be refused here.
    let existing =
        OpenOptions::new().write(true).open(output).map_err(write_error)?;
    // A link must keep pointing at the file, so the file behind it is replaced.
    let target = fs::canonicalize(output).map_err(write_error)?;

    let (temporary, file) = match create_temporary(&target) {
        Ok(created) => created,
        // The file can be writable although its directory is not.
        Err(err)
            if matches!(
                err.kind(),
                ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem
            ) =>
        {
            tracing::warn!(
                %err,
                "no temporary file can be created next to the output, \
                 so a failed write would lose the existing content"
            );

            return write_directly(output, content);
        }
        Err(err) => {
            return Err(format!(
                "failed to create a temporary file for {}: {err}",
                output.display()
            ));
        }
    };

    fill(file, &existing, content)
        .and_then(|()| {
            // Windows does not replace a file that is still open.
            drop(existing);
            fs::rename(&temporary, &target)
        })
        .map_err(|err| {
            remove_incomplete(&temporary);
            write_error(err)
        })
}

/// Whether `output` leads to a regular file that another one can replace.
fn is_replaceable(output: &Path) -> bool {
    !OPEN_FILE_PATHS.iter().any(|path| output.starts_with(path))
        && fs::metadata(output).is_ok_and(|metadata| metadata.is_file())
}

/// Creates a new file in the directory of `target`, because a rename cannot
/// cross file systems.
fn create_temporary(target: &Path) -> io::Result<(PathBuf, File)> {
    let mut attempt = 0;

    loop {
        // The name of the target is left out: with a suffix it could exceed
        // the length limit of the file system.
        let path = target.with_file_name(format!(
            ".emf-cli-{}-{attempt}.tmp",
            std::process::id()
        ));

        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(err)
                if err.kind() == ErrorKind::AlreadyExists
                    && attempt + 1 < MAX_TEMPORARY_NAMES =>
            {
                attempt += 1;
            }
            Err(err) => return Err(err),
        }
    }
}

/// Writes `content` to `file` and gives it the attributes of `existing`.
fn fill(mut file: File, existing: &File, content: &[u8]) -> io::Result<()> {
    let metadata = existing.metadata()?;

    // Only a privileged user can give a file away. For others the new file
    // belongs to the user who runs the command.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, fchown};

        let _ = fchown(&file, Some(metadata.uid()), Some(metadata.gid()));
    }

    file.set_permissions(metadata.permissions())?;
    file.write_all(content)?;
    // Some file systems report a full disk only here.
    file.sync_all()
}

fn write_directly(output: &Path, content: &[u8]) -> Result<(), String> {
    let mut file = File::create(output).map_err(|err| {
        format!("failed to create {}: {err}", output.display())
    })?;

    file.write_all(content).map_err(|err| {
        remove_incomplete(output);
        format!("failed to write {}: {err}", output.display())
    })
}

/// Removes the file that a failed write left at `path`.
///
/// Only a regular file is removed. The path can also name a device or a link,
/// such as `/dev/stdout`, which existed before and must stay.
fn remove_incomplete(path: &Path) {
    if !fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file()) {
        return;
    }

    if let Err(err) = fs::remove_file(path) {
        tracing::error!(%err, "failed to remove the incomplete output");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_temporary_skips_names_that_are_taken() {
        let dir = std::env::temp_dir()
            .join(format!("emf-cli-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let target = dir.join("out.svg");

        let (first, _) = create_temporary(&target).unwrap();
        let (second, _) = create_temporary(&target).unwrap();

        assert_ne!(first, second);
        assert_eq!(first.parent(), target.parent());
        assert_eq!(second.parent(), target.parent());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn only_regular_files_are_replaceable() {
        for (path, expected) in [
            (concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml"), true),
            (concat!(env!("CARGO_MANIFEST_DIR"), "/missing"), false),
            (env!("CARGO_MANIFEST_DIR"), false),
            ("/dev/null", false),
            ("/dev/stdout", false),
            ("/dev/fd/1", false),
        ] {
            assert_eq!(is_replaceable(Path::new(path)), expected, "{path}");
        }
    }
}
