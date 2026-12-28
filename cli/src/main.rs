use std::{
    error::Error,
    fs::{self, File},
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
};

use clap::Parser;
use tracing_subscriber::{
    EnvFilter,
    fmt::{format::FmtSpan, time::UtcTime},
};

/// Command-line for converting emf to svg.
///
/// # Example
///
/// ```sh
/// emf-cli --input sample.emf --output out.svg --verbose
/// emf-cli -i sample.emf -o out.svg --quiet
/// ```
#[derive(Clone, Debug, Parser)]
#[clap(author, version, about, long_about = None)]
struct Cli {
    /// The EMF file path to convert to SVG
    #[arg(short, long)]
    input: String,
    /// The destination file path to save converted SVG
    #[arg(short, long, default_value = "output.svg")]
    output: String,
    /// Omit logs except error log
    #[arg(short, long, conflicts_with = "verbose")]
    quiet: bool,
    /// Print debug logs (cannot be used with --quiet)
    #[arg(long)]
    verbose: bool,
}

/// Main entry point for emf-cli.
///
/// Reads an EMF file, converts it to SVG, and writes the result to the output
/// file. If the input is actually a WMF file, conversion automatically falls
/// back to the WMF player. Errors are logged to standard error and propagated
/// as a non-zero process exit code.
fn main() -> ExitCode {
    let cli = Cli::parse();

    let env_filter = {
        let level = if cli.verbose {
            "debug"
        } else if cli.quiet {
            "error"
        } else {
            "info"
        };

        EnvFilter::from_default_env()
            // Without a directive of its own, this crate loses even its
            // errors when `RUST_LOG` names other targets only.
            .add_directive(
                format!("emf_cli={level}").parse().expect("should be parsed"),
            )
            .add_directive(
                format!("emf_core={level}").parse().expect("should be parsed"),
            )
            .add_directive(
                format!("emf_converter={level}")
                    .parse()
                    .expect("should be parsed"),
            )
            .add_directive(
                format!("wmf_core={level}").parse().expect("should be parsed"),
            )
            .add_directive(
                format!("wmf_converter={level}")
                    .parse()
                    .expect("should be parsed"),
            )
    };

    tracing_subscriber::fmt::fmt()
        // .pretty()
        .with_ansi(false)
        .with_file(true)
        .with_line_number(true)
        .with_span_events(FmtSpan::CLOSE)
        .with_target(true)
        .with_timer(UtcTime::rfc_3339())
        // Debug logs quote text of the input without SVG escaping, so they
        // must not share a stream with an SVG that goes to stdout.
        .with_writer(io::stderr)
        // A failed write to the log would be reported with `eprintln!`, which
        // panics when stderr itself is closed, as in `2>&1 | head -1`.
        .log_internal_errors(false)
        .with_env_filter(env_filter)
        .init();

    let _span = tracing::info_span!(
        "main",
        input = %cli.input,
        output = %cli.output,
    )
    .entered();

    match run(cli.input.as_ref(), cli.output.as_ref()) {
        Ok(()) => {
            tracing::info!("Converted successfully.");
            ExitCode::SUCCESS
        }
        Err(err) => {
            tracing::error!(%err);
            ExitCode::FAILURE
        }
    }
}

/// Converts the file at `input` and writes the SVG to `output`.
///
/// `output` is not touched before the conversion has succeeded, so a file
/// that cannot be converted costs nothing that existed there.
fn run(input: &Path, output: &Path) -> Result<(), Box<dyn Error>> {
    let read_error =
        |err: io::Error| format!("failed to read {}: {err}", input.display());

    let mut source = File::open(input).map_err(read_error)?;

    if is_same_file(input, &source, output) {
        return Err("--input and --output must be different files".into());
    }

    let mut emf = vec![];
    source.read_to_end(&mut emf).map_err(read_error)?;

    let svg = emf_core::converter::convert_to_svg(emf.as_slice())?;

    let mut file = File::create(output).map_err(|err| {
        format!("failed to create {}: {err}", output.display())
    })?;

    if let Err(err) = file.write_all(&svg) {
        remove_partial_output(output);

        return Err(
            format!("failed to write {}: {err}", output.display()).into()
        );
    }

    Ok(())
}

/// Whether `output` leads to the regular file that was opened as the input,
/// also through links.
///
/// The opened file is compared instead of its path, because on macOS the
/// metadata of `/dev/stdin` does not identify the file behind it.
#[cfg(unix)]
fn is_same_file(_input: &Path, source: &File, output: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;

    let id = |metadata: io::Result<fs::Metadata>| {
        metadata
            .ok()
            .filter(fs::Metadata::is_file)
            .map(|metadata| (metadata.dev(), metadata.ino()))
    };

    id(source.metadata())
        .is_some_and(|source| id(fs::metadata(output)) == Some(source))
}

/// Whether both paths lead to the same file. Hard links are not recognized:
/// the standard library offers no stable file identity on these platforms.
#[cfg(not(unix))]
fn is_same_file(input: &Path, _source: &File, output: &Path) -> bool {
    fs::canonicalize(input).is_ok_and(|input| {
        fs::canonicalize(output).is_ok_and(|output| input == output)
    })
}

/// Removes the file that a failed write left at `output`.
///
/// Only a regular file is removed. The path can also name a device or a link,
/// such as `/dev/stdout`, which existed before and must stay.
fn remove_partial_output(output: &Path) {
    if !fs::symlink_metadata(output).is_ok_and(|metadata| metadata.is_file()) {
        return;
    }

    if let Err(err) = fs::remove_file(output) {
        tracing::error!(%err, "failed to remove the incomplete output");
    }
}
