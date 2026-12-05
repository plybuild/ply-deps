//! The command line: arguments, exit codes, stdout and stderr.
mod cli;
use std::{io, process::ExitCode};

fn main() -> ExitCode {
    // Rust starts with SIGPIPE ignored, so a closed pipe reaches output_error.
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let cpus = std::thread::available_parallelism().map_or(1, |n| n.get());
    let (mut stdout, mut stderr) = (io::stdout().lock(), io::stderr().lock());
    let code = cli::run(&args, &mut stdout, &mut stderr, cpus);
    ExitCode::from(code)
}
