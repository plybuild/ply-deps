use std::{
    fs,
    path::Path,
    process::{Command, Output},
};
use tempfile::TempDir;

fn tree(entries: &[(&str, &str)]) -> TempDir {
    let base = Path::new(env!("CARGO_TARGET_TMPDIR"));
    fs::create_dir_all(base).unwrap();
    let root = tempfile::tempdir_in(base).unwrap();
    for (path, text) in entries {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
}
fn cli(root: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_ply-deps")).current_dir(root).args(args).output().unwrap()
}
fn error(out: Output, exit: i32, code: &str) {
    assert_eq!(out.status.code(), Some(exit), "{:?}", out);
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(stderr.starts_with(&format!("ply-deps: error: {code}: ")), "{stderr}");
    assert_eq!(stderr.lines().count(), 1);
    assert!(stderr.ends_with('\n'));
}
#[test]
fn version_and_help() {
    let out = cli(Path::new("."), &["version"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(out.stdout, b"ply-deps 1.0.0\n");
    assert_eq!(out.stdout, format!("ply-deps {}\n", env!("CARGO_PKG_VERSION")).as_bytes());
    assert!(out.stderr.is_empty());
    let out = cli(Path::new("."), &["help"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(out.stderr.is_empty());
    let text = String::from_utf8(out.stdout).unwrap();
    for part in [
        "ply-deps measure",
        "ply-deps graph",
        "ply-deps version",
        "ply-deps help",
        "--limit",
        "--workers",
    ] {
        assert!(text.contains(part));
    }
}

#[test]
fn non_utf8_arguments_follow_usage_error_precedence() {
    use std::{ffi::OsString, os::unix::ffi::OsStringExt};
    let bad = OsString::from_vec(vec![0xff]);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/golden/02-usage-errors");
    let mut cases = vec![
        (vec![bad.clone()], "invalid_arguments"),
        (vec!["help".into(), bad.clone()], "invalid_arguments"),
        (vec!["version".into(), bad.clone()], "invalid_arguments"),
    ];
    for command in ["measure", "graph"] {
        cases.extend([
            (vec![command.into(), bad.clone()], "invalid_root"),
            (vec![command.into(), "tree".into(), bad.clone()], "invalid_module"),
            (
                vec![command.into(), "--workers".into(), bad.clone(), "tree".into()],
                "invalid_arguments",
            ),
            (vec![command.into(), "missing".into(), bad.clone()], "invalid_root"),
            (vec![command.into(), bad.clone(), "--workers=1".into()], "invalid_arguments"),
            (vec![command.into(), "tree".into(), bad.clone(), "-x".into()], "invalid_arguments"),
            (
                vec![command.into(), OsString::from_vec(b"--workers=\xff".to_vec()), "tree".into()],
                "invalid_arguments",
            ),
            (vec![command.into(), "--".into(), bad.clone()], "invalid_root"),
        ]);
    }
    let mut failures = vec![];
    for (args, code) in cases {
        let out = Command::new(env!("CARGO_BIN_EXE_ply-deps"))
            .current_dir(&root)
            .args(&args)
            .output()
            .unwrap();
        let prefix = format!("ply-deps: error: {code}:");
        if out.status.code() != Some(2)
            || !out.stdout.is_empty()
            || !out.stderr.starts_with(prefix.as_bytes())
        {
            failures.push(format!("{args:?}: {out:?}; want exit 2 and {prefix}"));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
#[test]
fn status_alone_decides_exit() {
    let good = tree(&[("a/A.java", "package a; class A {}")]);
    let partial =
        tree(&[("a/A.java", "package a; class A {}"), ("a/Bad.java", "package a; class {")]);
    let kotlin = tree(&[("a/A.java", "package a; class A {}"), ("K.kt", "")]);
    let split = tree(&[
        ("m1/pom.xml", ""),
        ("m2/pom.xml", ""),
        ("u/pom.xml", ""),
        ("m1/p/A.java", "package p; public class A {}"),
        ("m2/p/A.java", "package p; public class A {}"),
        ("u/u/U.java", "package u; import p.A; class U {}"),
        ("u/u/Bad.java", "package u; class {"),
    ]);
    for command in ["measure", "graph"] {
        for (root, exit, stderr) in [
            (&good, 0, ""),
            (&partial, 1, "ply-deps: incomplete: partial: package_dependencies_partial\n"),
            (&kotlin, 1, "ply-deps: incomplete: unavailable: kotlin_sources_present\n"),
            (
                &split,
                1,
                "ply-deps: incomplete: partial: package_dependencies_partial,split_package\n",
            ),
        ] {
            let out = cli(root.path(), &[command, "."]);
            assert_eq!(out.status.code(), Some(exit));
            assert_eq!(out.stderr, stderr.as_bytes());
            let text = String::from_utf8(out.stdout).unwrap();
            assert!(text.starts_with("{\"schema\":\"ply-deps"));
            assert!(text.ends_with("}\n"));
            assert_eq!(text.lines().count(), 1);
        }
    }
}
#[test]
fn root_and_module_errors_follow_precedence() {
    let root = tree(&[
        ("m/pom.xml", ""),
        ("m/M.java", "package m; class M {}"),
        ("nopom/N.java", "package n; class N {}"),
        ("empty/pom.xml", ""),
        ("file.txt", "x"),
        ("target/t/pom.xml", ""),
        ("target/t/T.java", "package t; class T {}"),
        (".hidden/pom.xml", ""),
        (".hidden/H.java", "package h; class H {}"),
    ]);
    std::os::unix::fs::symlink("m", root.path().join("link")).unwrap();
    let outside = tree(&[("pom.xml", ""), ("O.java", "package o; class O {}")]);
    for args in [["measure", "missing"], ["graph", "file.txt"], ["measure", ""]] {
        error(cli(root.path(), &args), 2, "invalid_root");
    }
    for module in [
        "nopom",
        "missing",
        ".",
        outside.path().to_str().unwrap(),
        "file.txt",
        "link",
        "target/t",
        ".hidden",
        "empty",
    ] {
        error(cli(root.path(), &["measure", ".", module]), 2, "invalid_module");
    }
    error(cli(root.path(), &["graph", ".", "m", "nopom"]), 2, "invalid_module");
    error(cli(root.path(), &["measure", "--limit", "0", "missing"]), 2, "invalid_arguments");
    error(cli(root.path(), &["measure", "missing", "nopom"]), 2, "invalid_root");
    fs::write(root.path().join("K.kt"), "").unwrap();
    assert_eq!(cli(root.path(), &["measure", ".", "empty"]).status.code(), Some(1));
    error(cli(root.path(), &["measure", ".", "missing"]), 2, "invalid_module");
}
#[test]
fn relative_absolute_and_symlink_roots_give_identical_paths() {
    let root = tree(&[
        ("m/pom.xml", ""),
        ("m/a/A.java", "package a; class A {}"),
        ("o/pom.xml", ""),
        ("o/b/B.java", "package b; class B {}"),
    ]);
    let links = tree(&[]);
    let link = links.path().join("root");
    std::os::unix::fs::symlink(root.path(), &link).unwrap();
    let root_text = root.path().to_str().unwrap();
    let abs_module = root.path().join("m");
    let link_module = link.join("m");
    let want = cli(root.path(), &["graph", ".", "m"]).stdout;
    assert!(String::from_utf8_lossy(&want).contains("\"files\":[\"m/a/A.java\"]"));
    for args in [
        vec!["graph", root_text, "m"],
        vec!["graph", root_text, abs_module.to_str().unwrap()],
        vec!["graph", ".", "./m", "m/"],
        vec!["graph", link.to_str().unwrap(), "m"],
        vec!["graph", link.to_str().unwrap(), link_module.to_str().unwrap()],
        vec!["graph", "m/..", "m"],
    ] {
        let out = cli(root.path(), &args);
        assert_eq!(out.status.code(), Some(0), "{out:?}");
        assert_eq!(out.stdout, want);
    }
}
#[test]
fn closed_stdout_is_output_error() {
    let root = tree(&[("a/A.java", "package a; class A {}")]);
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let out = Command::new(env!("CARGO_BIN_EXE_ply-deps"))
        .args(["graph", "."])
        .current_dir(root.path())
        .stdout(writer)
        .output()
        .unwrap();
    error(out, 3, "output_error");
}
#[test]
fn non_utf8_path_is_exit_three_before_kotlin() {
    use std::os::unix::ffi::OsStringExt;
    let root = tree(&[("K.kt", "")]);
    let path = root.path().join(std::ffi::OsString::from_vec(b"bad\xff.java".to_vec()));
    if let Err(e) = fs::write(path, "") {
        assert_eq!(e.raw_os_error(), Some(92), "unexpected filesystem error: {e}");
        return; // Some filesystems reject non-UTF-8 names.
    }
    error(cli(root.path(), &["measure", "."]), 3, "unsupported_path_encoding");
}

#[test]
fn malformed_arguments_are_usage_errors() {
    let cases: &[&[&str]] = &[
        &[],
        &[""],
        &["scan", "tree"],
        &["Measure", "tree"],
        &["--limit", "1", "measure", "tree"],
        &["measure"],
        &["graph"],
        &["measure", "--limit", "1"],
        &["measure", "--"],
        &["measure", "--verbose", "tree"],
        &["measure", "--help"],
        &["measure", "--Limit", "1", "tree"],
        &["measure", "--limit-x=1", "tree"],
        &["measure", "-l", "1", "tree"],
        &["measure", "-limit", "1", "tree"],
        &["measure", "-", "tree"],
        &["graph", "--limit", "1", "tree"],
        &["graph", "--limit=1", "tree"],
        &["measure", "tree", "--limit", "1"],
        &["measure", "tree", "--workers=1"],
        &["measure", "tree", "-x"],
        &["measure", "tree", "--", "m"],
        &["graph", "tree", "m", "--workers", "2"],
        &["measure", "--limit", "1", "--limit", "1", "tree"],
        &["measure", "--limit=1", "--limit", "2", "tree"],
        &["graph", "--workers", "1", "--workers=1", "tree"],
        &["measure", "--limit", "01", "tree"],
        &["measure", "--limit", "+1", "tree"],
        &["measure", "--limit", "-1", "tree"],
        &["measure", "--limit", " 1", "tree"],
        &["measure", "--limit", "1 ", "tree"],
        &["measure", "--limit", "1.0", "tree"],
        &["measure", "--limit", "1e3", "tree"],
        &["measure", "--limit", "0x10", "tree"],
        &["measure", "--limit", "١", "tree"],
        &["measure", "--limit", "", "tree"],
        &["measure", "--limit=", "tree"],
        &["measure", "--limit", "ten", "tree"],
        &["measure", "--limit", "--workers", "1", "tree"],
        &["measure", "--limit"],
        &["measure", "--workers"],
        &["measure", "--limit", "0", "tree"],
        &["measure", "--limit", "1000001", "tree"],
        &["measure", "--limit", "99999999999999999999999999", "tree"],
        &["measure", "--workers", "0", "tree"],
        &["measure", "--workers", "257", "tree"],
        &["graph", "--workers", "00", "tree"],
        &["version", "tree"],
        &["version", "--limit", "1"],
        &["help", "measure"],
        &["help", "--"],
    ];
    for args in cases {
        error(cli(Path::new("."), args), 2, "invalid_arguments");
    }
}

#[test]
fn unreadable_files_and_directories_are_incomplete_not_exit_three() {
    use std::os::unix::fs::PermissionsExt;
    let root = tree(&[
        ("a/A.java", "package a; class A {}"),
        ("a/Locked.java", "package a; class Locked {}"),
        ("b/B.java", "package b; class B {}"),
    ]);
    let fifo = root.path().join("a/Pipe.java");
    assert!(Command::new("mkfifo").arg(&fifo).status().unwrap().success());
    let file = root.path().join("a/Locked.java");
    let dir = root.path().join("b");
    // Restore permissions even if an assertion fails.
    struct Restore(Vec<std::path::PathBuf>);
    impl Drop for Restore {
        fn drop(&mut self) {
            for path in &self.0 {
                fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
            }
        }
    }
    let _restore = Restore(vec![file.clone(), dir.clone()]);
    fs::set_permissions(&file, fs::Permissions::from_mode(0o0)).unwrap();
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o0)).unwrap();
    assert!(fs::read(&file).is_err(), "mode 000 must prevent reading; do not run as root");
    assert!(fs::read_dir(&dir).is_err());
    let out = cli(root.path(), &["measure", "."]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(out.stderr, b"ply-deps: incomplete: partial: package_dependencies_partial\n");
    let text = String::from_utf8(out.stdout).unwrap();
    for expected in [
        r#"{"path":"a/Locked.java","category":"production","reason":"read_error"}"#,
        r#"{"path":"a/Pipe.java","category":"production","reason":"not_regular_file"}"#,
        r#""unreadable_directories":{"items":["b"],"total":1,"truncated":false}"#,
    ] {
        assert!(text.contains(expected), "missing {expected}");
    }
}
