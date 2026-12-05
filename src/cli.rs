//! Command line parsing, exit codes and output. Documents are complete before IO.
mod arguments;
use arguments::{Invocation, parse};
use ply_deps::{graph::Status, pipeline};
use std::{ffi::OsString, io::Write};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const INVALID_ARGUMENTS: &str = "invalid_arguments";
const OUTPUT_ERROR: &str = "output_error";
const USAGE: &str = r#"ply-deps measures dependencies (reach and cycles) between the packages of Java code.

Usage:
  ply-deps measure [--limit N] [--workers N] <root> [<module>...]
  ply-deps graph   [--workers N] <root> [<module>...]
  ply-deps version
  ply-deps help

Commands:
  measure   Write the document ply-deps/v1: D, R, what limits the value, and top lists.
  graph     Write the document ply-deps-graph/v1: the whole package graph.
  version   Write the version.
  help      Write this text.

Arguments:
  <root>         The directory to measure.
  <module>...    Measure only these Maven modules: directories under the root with a pom.xml.
  --limit N      The largest number of elements in each top list, 1 to 1000000. Default 10.
  --workers N    The number of parallel workers, 1 to 256. Default: the number of CPUs.
  --             Ends the flags; what follows is the root and the modules.

Exit codes:
  0  The measurement is complete.
  1  The document is written, but the graph is partial or unavailable; the document says why.
  2  Usage error. Nothing is written to stdout.
  3  The run could not be completed. Discard stdout.
"#;

pub fn run(args: &[OsString], stdout: &mut impl Write, stderr: &mut impl Write, cpus: usize) -> u8 {
    let invoked = match parse(args, cpus) {
        Ok(i) => i,
        Err(e) => return fail(stderr, INVALID_ARGUMENTS, &e),
    };
    let request = match invoked {
        Invocation::Version => {
            return write(stdout, stderr, format!("ply-deps {VERSION}\n").as_bytes());
        }
        Invocation::Help => return write(stdout, stderr, USAGE.as_bytes()),
        Invocation::Run(r) => r,
    };
    let outcome = match pipeline::run(&request) {
        Ok(o) => o,
        Err(e) => return fail(stderr, e.code.as_str(), &e.text),
    };
    let exit = write(stdout, stderr, &outcome.document);
    if exit != 0 {
        return exit;
    }
    if outcome.status != Status::Complete {
        let _ = writeln!(
            stderr,
            "ply-deps: incomplete: {}: {}",
            outcome.status.as_str(),
            outcome.reasons.join(",")
        );
        return 1;
    }
    0
}
fn write(stdout: &mut impl Write, stderr: &mut impl Write, content: &[u8]) -> u8 {
    match stdout.write(content) {
        Ok(n) if n == content.len() => 0,
        Ok(_) => fail(stderr, OUTPUT_ERROR, "short write"),
        Err(e) => fail(stderr, OUTPUT_ERROR, &e.to_string()),
    }
}
pub fn fail(stderr: &mut impl Write, code: &str, text: &str) -> u8 {
    let line: String =
        text.chars().map(|c| if c < '\x20' || c == '\x7f' { ' ' } else { c }).collect();
    let _ = writeln!(stderr, "ply-deps: error: {code}: {line}");
    match code {
        INVALID_ARGUMENTS | "invalid_root" | "invalid_module" => 2,
        _ => 3,
    }
}

#[cfg(test)]
mod tests;
