//! The golden set under testdata/golden: Java trees, the expected stdout of
//! each run, and the index cases.json. A run is checked by executing the
//! binary with the run's arguments in the directory of its case, and comparing
//! the exit code and stdout byte for byte; at a usage error also the start of
//! stderr.

use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::Command;

use ply_deps::report::{Writer, compare};
use serde_json::Value;

/// One element of cases.json.
#[derive(Debug)]
struct Run {
    /// The name of the directory.
    case: String,
    /// The rules the case tries, sorted.
    rules: Vec<String>,
    /// The arguments after the name of the binary.
    args: Vec<String>,
    exit: u64,
    /// The file with the expected stdout, relative to the case's directory.
    /// None when stdout shall be empty.
    stdout: Option<String>,
    /// The error code that stderr shall start with. None without an error.
    error: Option<String>,
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/golden")
}

fn read_index() -> (Vec<u8>, Vec<Run>) {
    let content = fs::read(golden_dir().join("cases.json")).expect("cases.json is read");
    let index: Value = serde_json::from_slice(&content).expect("cases.json is JSON");
    let text = |v: &Value| v.as_str().map(String::from);
    let list = |v: &Value| -> Vec<String> {
        let items = v.as_array().expect("a list of strings").iter();
        items.map(|item| text(item).expect("a string")).collect()
    };
    let runs = index.as_array().expect("cases.json is a list").iter();
    let runs = runs.map(|run| Run {
        case: text(&run["case"]).expect("case is a string"),
        rules: list(&run["rules"]),
        args: list(&run["args"]),
        exit: run["exit"].as_u64().expect("exit is an integer"),
        stdout: text(&run["stdout"]),
        error: text(&run["error"]),
    });
    (content, runs.collect())
}

/// The canonical bytes of the index.
fn write_index(runs: &[&Run]) -> Vec<u8> {
    fn list(w: &mut Writer, items: &[String]) {
        w.begin_list();
        for item in items {
            w.string(item);
        }
        w.end_list();
    }
    fn nullable(w: &mut Writer, text: &Option<String>) {
        match text {
            Some(text) => w.string(text),
            None => w.null(),
        }
    }
    let mut w = Writer::default();
    w.begin_list();
    for r in runs {
        w.begin_object();
        w.field("case");
        w.string(&r.case);
        w.field("rules");
        list(&mut w, &r.rules);
        w.field("args");
        list(&mut w, &r.args);
        w.field("exit");
        w.int(r.exit);
        w.field("stdout");
        nullable(&mut w, &r.stdout);
        w.field("error");
        nullable(&mut w, &r.error);
        w.end_object();
    }
    w.end_list();
    w.finish().expect("the index is one list")
}

/// Runs the command with the run's arguments in the case's directory and
/// lists what differs from the expectation. A missing file with the expected
/// stdout is a problem that names the file: a run of the index is always
/// checked.
fn run_golden(command: &[&str], dir: &Path, run: &Run) -> Vec<String> {
    let case_dir = dir.join(&run.case);
    let mut want = Vec::new();
    if let Some(name) = &run.stdout {
        match fs::read(case_dir.join(name)) {
            Ok(content) => want = content,
            Err(e) if e.kind() == ErrorKind::NotFound => {
                return vec![format!("the expected stdout {}/{name} is missing", run.case)];
            }
            Err(e) => return vec![format!("{}/{name}: {e}", run.case)],
        }
    }
    let output = Command::new(command[0])
        .args(&command[1..])
        .args(&run.args)
        .current_dir(&case_dir)
        .output();
    let output = match output {
        Ok(output) => output,
        Err(e) => return vec![format!("{}: {e}", command[0])],
    };
    let stderr = String::from_utf8_lossy(&output.stderr);
    let mut problems = Vec::new();
    if output.status.code().map(i64::from) != i64::try_from(run.exit).ok() {
        problems.push(format!("{}, want {}; stderr: {stderr:?}", output.status, run.exit));
    }
    if let Some(difference) = difference(&output.stdout, &want) {
        problems.push(format!("stdout: {difference}"));
    }
    if let Some(code) = &run.error {
        let prefix = format!("ply-deps: error: {code}: ");
        if !stderr.starts_with(&prefix) {
            problems.push(format!("stderr = {stderr:?}, want it to start with {prefix:?}"));
        }
    }
    problems
}

/// Describes the first byte where got and want differ. None when they are equal.
fn difference(got: &[u8], want: &[u8]) -> Option<String> {
    if got == want {
        return None;
    }
    let at = got.iter().zip(want).take_while(|(a, b)| a == b).count();
    let window = |bytes: &[u8]| {
        let near = &bytes[at.saturating_sub(40)..bytes.len().min(at + 40)];
        String::from_utf8_lossy(near).into_owned()
    };
    Some(format!(
        "differs at byte {at} ({} bytes, want {}): got …{:?}…, want …{:?}…",
        got.len(),
        want.len(),
        window(got),
        window(want)
    ))
}

// The index is written as the documents are: one line, fixed field order, no
// white space. It is sorted on the case, then on the arguments element by
// element.
#[test]
fn index_is_canonical_and_sorted() {
    let (content, runs) = read_index();
    assert!(!runs.is_empty(), "cases.json lists no run");
    let mut sorted: Vec<&Run> = runs.iter().collect();
    sorted.sort_by(|a, b| compare(&a.case, &b.case).then_with(|| a.args.cmp(&b.args)));
    assert_eq!(difference(&content, &write_index(&sorted)), None);
}

#[test]
fn every_file_of_the_index_exists() {
    let dir = golden_dir();
    let (_, runs) = read_index();
    let mut missing = Vec::new();
    for r in &runs {
        if !dir.join(&r.case).is_dir() {
            missing.push(format!("{}/", r.case));
        }
        if let Some(name) = &r.stdout
            && !dir.join(&r.case).join(name).is_file()
        {
            missing.push(format!("{}/{name}", r.case));
        }
    }
    missing.dedup();
    assert!(missing.is_empty(), "cases.json points to what is missing: {missing:#?}");
}

// Every run of the index gives the expected exit code and stdout, and at a
// usage error the expected error code on stderr.
#[test]
fn golden_runs() {
    let dir = golden_dir();
    let (_, runs) = read_index();
    let mut problems = Vec::new();
    for r in &runs {
        for problem in run_golden(&[env!("CARGO_BIN_EXE_ply-deps")], &dir, r) {
            problems.push(format!("{} {:?}: {problem}", r.case, r.args));
        }
    }
    assert!(problems.is_empty(), "{} problems:\n{}", problems.len(), problems.join("\n"));
}

#[test]
fn usage_errors_match_golden_exit_and_stderr_code() {
    let dir = golden_dir();
    let (_, runs) = read_index();
    let usage_errors: Vec<_> = runs.iter().filter(|r| r.exit == 2).collect();
    assert!(!usage_errors.is_empty());
    let mut problems = vec![];
    for run in usage_errors {
        assert!(run.error.is_some(), "missing error code: {} {:?}", run.case, run.args);
        assert!(run.stdout.is_none(), "usage errors must have empty stdout");
        for problem in run_golden(&[env!("CARGO_BIN_EXE_ply-deps")], &dir, run) {
            problems.push(format!("{} {:?}: {problem}", run.case, run.args));
        }
    }
    assert!(problems.is_empty(), "{}", problems.join("\n"));
}

/// What a scripted command line does for one argument list.
struct Script {
    stdout: &'static str,
    stderr: &'static str,
    exit: u8,
}

/// What the index says of a run: exit, stdout file and error code.
type Expectation = (u64, Option<&'static str>, Option<&'static str>);

/// A run against a scripted command line: the name; the arguments; what the
/// index says; what the command line does; the content of the file with the
/// expected stdout, None for no file; and what each problem contains, in order.
type ScriptedRun = (
    &'static str,
    &'static [&'static str],
    Expectation,
    Script,
    Option<&'static str>,
    &'static [&'static str],
);

// The runner itself, against a scripted command line: a shell script in the
// case's directory that answers only the run's own arguments.
#[test]
fn runner_compares_exit_stdout_and_stderr_prefix() {
    const DOCUMENT: &str = "{\"schema\":\"ply-deps/v1\"}\n";
    const MEASURE: &[&str] = &["measure", "tree"];
    const GONE: &[&str] = &["measure", "gone"];
    let document = |exit, stdout: &'static str| (exit, Some(stdout), None);
    let usage_error = |code: &'static str| (2, None, Some(code));
    let script = |stdout, stderr, exit| Script { stdout, stderr, exit };
    #[rustfmt::skip]
    let cases: Vec<ScriptedRun> = vec![
        ("the same exit and stdout", MEASURE, document(0, "measure.json"),
            script(DOCUMENT, "", 0), Some(DOCUMENT), &[]),
        ("exit 1 with its document and a line on stderr", MEASURE, document(1, "measure.json"),
            script(DOCUMENT, "ply-deps: incomplete: partial: split_package\n", 1), Some(DOCUMENT), &[]),
        ("another exit code", MEASURE, document(0, "measure.json"),
            script(DOCUMENT, "", 1), Some(DOCUMENT), &["exit status: 1, want 0"]),
        ("one byte differs", MEASURE, document(0, "measure.json"),
            script("{\"schema\":\"ply-deps/v2\"}\n", "", 0), Some(DOCUMENT), &["stdout: differs at byte 21"]),
        ("the line feed is missing", MEASURE, document(0, "measure.json"),
            script("{\"schema\":\"ply-deps/v1\"}", "", 0), Some(DOCUMENT), &["stdout: differs at byte 24"]),
        ("more bytes than expected", MEASURE, document(0, "measure.json"),
            script("{\"schema\":\"ply-deps/v1\"}\n\n", "", 0), Some(DOCUMENT), &["stdout: differs at byte 25"]),
        ("exit and stdout both differ", &["graph", "tree"], document(0, "graph.json"),
            script("", "ply-deps: error: internal_error: x\n", 3), Some(DOCUMENT),
            &["exit status: 3, want 0", "stdout: differs at byte 0"]),
        ("the arguments reach the command line", &["measure", "--limit", "1", "tree", "m"], document(0, "limit.json"),
            script(DOCUMENT, "", 0), Some(DOCUMENT), &[]),
        ("the expected file is missing", MEASURE, document(0, "measure.json"),
            script(DOCUMENT, "", 0), None, &["the expected stdout some-case/measure.json is missing"]),
        ("a usage error", &["measure", "--limit", "0", "tree"], usage_error("invalid_arguments"),
            script("", "ply-deps: error: invalid_arguments: --limit must be 1 to 1000000\n", 2), None, &[]),
        ("a usage error with another code", GONE, usage_error("invalid_root"),
            script("", "ply-deps: error: invalid_arguments: x\n", 2), None,
            &["want it to start with \"ply-deps: error: invalid_root: \""]),
        ("a usage error without the error line", GONE, usage_error("invalid_root"),
            script("", "invalid_root: gone\n", 2), None,
            &["want it to start with \"ply-deps: error: invalid_root: \""]),
        ("a usage error that writes to stdout", GONE, usage_error("invalid_root"),
            script("{}\n", "ply-deps: error: invalid_root: gone\n", 2), None, &["stdout: differs at byte 0"]),
    ];
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("golden-runner");
    if root.exists() {
        fs::remove_dir_all(&root).unwrap();
    }
    for (i, (name, args, (exit, stdout, error), script, expected, want)) in
        cases.into_iter().enumerate()
    {
        let run = Run {
            case: "some-case".to_string(),
            rules: vec![],
            args: args.iter().map(|arg| arg.to_string()).collect(),
            exit,
            stdout: stdout.map(String::from),
            error: error.map(String::from),
        };
        let dir = root.join(i.to_string());
        let case_dir = dir.join(&run.case);
        fs::create_dir_all(&case_dir).unwrap();
        // The script is found only in the case's directory, and it answers
        // only the arguments of the run. No text has a single quote.
        let fake = format!(
            "[ \"$*\" = '{}' ] || exit 99\nprintf '%s' '{}'\nprintf '%s' '{}' >&2\nexit {}\n",
            run.args.join(" "),
            script.stdout,
            script.stderr,
            script.exit
        );
        fs::write(case_dir.join("fake.sh"), fake).unwrap();
        if let Some(expected) = expected {
            fs::write(case_dir.join(run.stdout.as_ref().unwrap()), expected).unwrap();
        }
        let problems = run_golden(&["sh", "fake.sh"], &dir, &run);
        assert_eq!(problems.len(), want.len(), "{name}: problems = {problems:?}");
        for (problem, want) in problems.iter().zip(want) {
            assert!(problem.contains(want), "{name}: {problem:?} does not contain {want:?}");
        }
    }
    fs::remove_dir_all(&root).unwrap();
}

// Every document-producing invocation keeps its bytes across worker counts.
#[test]
fn golden_documents_are_deterministic() {
    let dir = golden_dir();
    let (_, runs) = read_index();
    for mut run in runs.into_iter().filter(|r| r.stdout.is_some()) {
        let original = run.args.clone();
        for workers in ["1", "2", "16"] {
            run.args = set_workers(&original, workers);
            for repetition in 0..3 {
                let problems = run_golden(&[env!("CARGO_BIN_EXE_ply-deps")], &dir, &run);
                assert!(
                    problems.is_empty(),
                    "{} {:?}, repetition {repetition}: {}",
                    run.case,
                    run.args,
                    problems.join("\n")
                );
            }
        }
    }
}
fn set_workers(args: &[String], workers: &str) -> Vec<String> {
    let mut out = args.to_vec();
    for i in 1..out.len() {
        if out[i] == "--" {
            break;
        }
        if out[i] == "--workers" {
            out[i + 1] = workers.into();
            return out;
        }
        if out[i].starts_with("--workers=") {
            out[i] = format!("--workers={workers}");
            return out;
        }
    }
    out.splice(1..1, ["--workers".into(), workers.into()]);
    out
}
