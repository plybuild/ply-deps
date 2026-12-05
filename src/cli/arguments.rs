use ply_deps::pipeline::{Command, Request};
use std::ffi::OsString;

#[derive(Debug, Eq, PartialEq)]
pub(super) enum Invocation {
    Version,
    Help,
    Run(Request),
}
pub(super) fn parse(args: &[OsString], cpus: usize) -> Result<Invocation, String> {
    let Some(command) = args.first() else {
        return Err("no command; the commands are measure, graph, version and help".into());
    };
    let command = match command.to_str() {
        Some(name @ ("version" | "help")) => {
            if args.len() != 1 {
                return Err(format!("{name} takes no arguments"));
            }
            return Ok(if command == "version" { Invocation::Version } else { Invocation::Help });
        }
        Some("measure") => Command::Measure,
        Some("graph") => Command::Graph,
        _ => {
            return Err(format!(
                "unknown command {command:?}; the commands are measure, graph, version and help"
            ));
        }
    };
    let (mut limit, mut workers) = (None, None);
    let mut at = 1;
    while at < args.len() {
        let arg = &args[at];
        if arg == "--" {
            at += 1;
            break;
        }
        if !arg.as_encoded_bytes().starts_with(b"-") {
            if let Some(later) =
                args[at + 1..].iter().find(|s| s.as_encoded_bytes().starts_with(b"-"))
            {
                return Err(format!(
                    "{later:?} stands after the root; flags stand before it, and \"--\" before the root lets an argument start with a hyphen"
                ));
            }
            break;
        }
        let Some(flag) = arg.as_encoded_bytes().strip_prefix(b"--") else {
            return Err(format!("{arg:?} is not a flag; flags are written with two hyphens"));
        };
        let mut parts = flag.splitn(2, |byte| *byte == b'=');
        let name = parts.next().unwrap();
        let inline = parts.next();
        let (slot, max) = match name {
            b"workers" => (&mut workers, 256),
            b"limit" if command == Command::Measure => (&mut limit, 1_000_000),
            _ => {
                return Err(format!(
                    "{} has no flag --{}",
                    args[0].to_string_lossy(),
                    String::from_utf8_lossy(name)
                ));
            }
        };
        let name = std::str::from_utf8(name).unwrap();
        if slot.is_some() {
            return Err(format!("--{name} is given twice"));
        }
        let value = match inline {
            Some(value) => value,
            None => {
                at += 1;
                args.get(at).ok_or_else(|| format!("--{name} needs a value"))?.as_encoded_bytes()
            }
        };
        let n = number(value, max).ok_or_else(|| format!("--{name} is an integer from 1 to {max}, written with digits only and no leading zero; got {:?}", String::from_utf8_lossy(value)))?;
        *slot = Some(n);
        at += 1;
    }
    let root = args
        .get(at)
        .ok_or_else(|| format!("{} needs a root directory", args[0].to_string_lossy()))?;
    Ok(Invocation::Run(Request {
        command,
        root: root.into(),
        modules: args[at + 1..].to_vec(),
        limit: limit.unwrap_or(if command == Command::Measure { 10 } else { 0 }),
        workers: workers.unwrap_or(cpus.clamp(1, 256)),
    }))
}
fn number(text: &[u8], max: usize) -> Option<usize> {
    if text.is_empty() || text.starts_with(b"0") {
        return None;
    }
    let mut n = 0usize;
    for &byte in text {
        if !byte.is_ascii_digit() {
            return None;
        }
        n = n.checked_mul(10)?.checked_add(usize::from(byte - b'0'))?;
        if n > max {
            return None;
        }
    }
    Some(n)
}
