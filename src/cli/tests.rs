use super::*;
use ply_deps::pipeline::Command;
use std::{io, path::PathBuf};

fn args(text: &str) -> Vec<OsString> {
    text.split_whitespace().map(OsString::from).collect()
}
#[test]
fn arguments_preserve_positionals_and_clamp_default_workers() {
    for (text, cpus, command, limit, workers, root, modules) in [
        ("measure tree", 8, Command::Measure, 10, 8, "tree", vec![]),
        ("measure tree m1 m2/sub", 8, Command::Measure, 10, 8, "tree", vec!["m1", "m2/sub"]),
        ("measure --limit 1 tree", 8, Command::Measure, 1, 8, "tree", vec![]),
        ("measure --limit=1000000 tree", 8, Command::Measure, 1000000, 8, "tree", vec![]),
        ("measure --workers 1 --limit 5 tree m", 8, Command::Measure, 5, 1, "tree", vec!["m"]),
        ("measure --limit=5 --workers=256 tree", 8, Command::Measure, 5, 256, "tree", vec![]),
        ("measure -- tree", 8, Command::Measure, 10, 8, "tree", vec![]),
        (
            "measure --limit 3 -- -root --limit -m",
            8,
            Command::Measure,
            3,
            8,
            "-root",
            vec!["--limit", "-m"],
        ),
        ("measure -- -- x", 8, Command::Measure, 10, 8, "--", vec!["x"]),
        ("graph tree", 8, Command::Graph, 0, 8, "tree", vec![]),
        ("graph --workers 16 tree m", 8, Command::Graph, 0, 16, "tree", vec!["m"]),
        ("graph --workers=2 -- tree", 8, Command::Graph, 0, 2, "tree", vec![]),
        ("measure tree", 1, Command::Measure, 10, 1, "tree", vec![]),
        ("measure tree", 512, Command::Measure, 10, 256, "tree", vec![]),
        ("graph tree", 300, Command::Graph, 0, 256, "tree", vec![]),
        ("graph tree", 0, Command::Graph, 0, 1, "tree", vec![]),
    ] {
        let want = Invocation::Run(pipeline::Request {
            command,
            limit,
            workers,
            root: PathBuf::from(root),
            modules: modules.into_iter().map(OsString::from).collect(),
        });
        assert_eq!(parse(&args(text), cpus).unwrap(), want, "{text}");
    }
    assert_eq!(parse(&args("version"), 8).unwrap(), Invocation::Version);
    assert_eq!(parse(&args("help"), 8).unwrap(), Invocation::Help);
}
#[test]
fn parsing_preserves_non_utf8_root_and_modules_for_path_validation() {
    use std::os::unix::ffi::OsStringExt;
    let root = OsString::from_vec(b"root\xff".to_vec());
    let module = OsString::from_vec(b"module\xff".to_vec());
    for command in ["measure", "graph"] {
        let args = vec![command.into(), root.clone(), module.clone()];
        let Invocation::Run(request) = parse(&args, 1).unwrap() else {
            panic!("expected a run");
        };
        assert_eq!(request.root.as_os_str(), root);
        assert_eq!(request.modules, vec![module.clone()]);
    }
}
struct FailingWriter {
    accept: usize,
    written: Vec<u8>,
    short: bool,
}
impl io::Write for FailingWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let n = self.accept.min(bytes.len());
        self.written.extend_from_slice(&bytes[..n]);
        self.accept -= n;
        if self.short || n == bytes.len() {
            Ok(n)
        } else {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "the reader went away"))
        }
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
#[test]
fn failed_and_short_writes_are_exit_three_with_only_a_prefix() {
    let root = format!("{}/testdata/golden/01-reach-hand/tree", env!("CARGO_MANIFEST_DIR"));
    let arguments = vec!["measure".into(), root.into()];
    let (mut whole, mut stderr) = (vec![], vec![]);
    assert_eq!(run(&arguments, &mut whole, &mut stderr, 2), 0);
    assert!(stderr.is_empty());
    for accept in [0, 1, 100, whole.len() - 1] {
        for short in [false, true] {
            let mut stdout = FailingWriter { accept, written: vec![], short };
            let mut stderr = vec![];
            assert_eq!(run(&arguments, &mut stdout, &mut stderr, 2), 3);
            assert!(stderr.starts_with(b"ply-deps: error: output_error: "));
            assert_eq!(stdout.written, whole[..accept]);
        }
    }
    // A failed output takes precedence over an incomplete graph.
    let base = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".build/tmp");
    std::fs::create_dir_all(&base).unwrap();
    let root = tempfile::tempdir_in(base).unwrap();
    std::fs::write(root.path().join("K.kt"), "").unwrap();
    let arguments = vec!["measure".into(), root.path().to_str().unwrap().into()];
    let mut stdout = FailingWriter { accept: 10, written: vec![], short: false };
    let mut stderr = vec![];
    assert_eq!(run(&arguments, &mut stdout, &mut stderr, 2), 3);
    assert!(stderr.starts_with(b"ply-deps: error: output_error: "));
}
#[test]
fn error_codes_and_single_line_text() {
    for (code, exit) in [
        ("invalid_arguments", 2),
        ("invalid_root", 2),
        ("invalid_module", 2),
        ("input_too_large", 3),
        ("unsupported_path_encoding", 3),
        ("output_error", 3),
        ("internal_error", 3),
        ("anything_else", 3),
    ] {
        let mut stderr = vec![];
        assert_eq!(fail(&mut stderr, code, "first line\nsecond\rline\x00\x7f"), exit);
        assert_eq!(
            String::from_utf8(stderr).unwrap(),
            format!("ply-deps: error: {code}: first line second line  \n")
        );
    }
}
