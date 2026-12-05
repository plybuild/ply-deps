use super::*;
use crate::facts::Layer;
use std::ffi::OsString;
use std::fs;
use std::os::unix::{
    ffi::OsStringExt,
    fs::{PermissionsExt, symlink},
};
use std::process::Command;

fn tree(entries: &[&str]) -> tempfile::TempDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join(".build/tmp");
    fs::create_dir_all(&base).unwrap();
    let root = tempfile::tempdir_in(base).unwrap();
    for entry in entries {
        let (name, content) = entry.split_once('=').unwrap_or((entry, ""));
        let (name, target) = name.split_once(" -> ").map_or((name, None), |(a, b)| (a, Some(b)));
        let path = root.path().join(name.trim_end_matches(['/', '|']));
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        if let Some(target) = target {
            symlink(target, path).unwrap();
        } else if name.ends_with('/') {
            fs::create_dir_all(path).unwrap();
        } else if name.ends_with('|') {
            fifo(&path);
        } else {
            fs::write(path, content).unwrap();
        }
    }
    root
}
fn fifo(path: &Path) {
    assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
}
fn select(root: &Path, modules: &[&str]) -> Selection {
    walk(root, &modules.iter().map(OsString::from).collect::<Vec<_>>()).unwrap()
}
fn candidate<'a>(s: &'a Selection, path: &str) -> &'a Candidate {
    s.candidates.iter().find(|c| c.source.path == path).unwrap()
}
fn rows(s: &Selection) -> Vec<String> {
    s.candidates
        .iter()
        .map(|c| {
            format!(
                "{} {} {}{}{}",
                c.source.path,
                c.source.module,
                if c.source.layer == Layer::Test { "test" } else { "production" },
                c.reason.map(|r| format!(" {}", r.as_str())).unwrap_or_default(),
                if c.in_scope { "" } else { " outside" }
            )
        })
        .collect()
}
struct ModeGuard(PathBuf);
impl Drop for ModeGuard {
    fn drop(&mut self) {
        fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755)).unwrap();
    }
}
fn unreadable(root: &Path, name: &str, mode: u32) -> ModeGuard {
    let path = if name == "." { root.to_path_buf() } else { root.join(name) };
    let dir = path.is_dir();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
    let guard = ModeGuard(path.clone());
    if mode == 0 {
        assert!(
            if dir { fs::read_dir(&path).is_err() } else { fs::read(&path).is_err() },
            "mode 000 must actually prevent reading"
        );
    }
    guard
}

#[test]
fn header_tables() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../testdata/facts/headers.json")).unwrap();
    for case in cases.as_array().unwrap() {
        let content = case["Source"]
            .as_str()
            .map(|s| s.as_bytes().to_vec())
            .unwrap_or_else(|| serde_json::from_value(case["Bytes"].clone()).unwrap());
        if case["Kind"] == "generated" {
            assert_eq!(
                generated(&content),
                case["OK"].as_bool().unwrap(),
                "{}",
                String::from_utf8_lossy(&content)
            );
        } else {
            assert_eq!(
                package_header(&content),
                case["OK"].as_bool().unwrap().then(|| case["Name"].as_str().unwrap().into()),
                "{}",
                String::from_utf8_lossy(&content)
            );
        }
    }
}

#[test]
fn deep_directory_walk_uses_default_worker_stack() {
    const TEST: &str = "scan::tests::deep_directory_walk_uses_default_worker_stack";
    if std::env::var("SCAN_DEEP_WORKER").as_deref() == Ok(TEST) {
        std::thread::spawn(|| {
            let mut walker = Walker::default();
            let mut calls = 0;
            walker.walk(Path::new("."), &mut |_| {
                calls += 1;
                Directory {
                    entries: vec![if calls <= 10_000 {
                        Entry { name: "d".into(), kind: EntryKind::Directory }
                    } else {
                        Entry { name: "A.java".into(), kind: EntryKind::Regular }
                    }],
                    failed: false,
                }
            });
            assert_eq!(calls, 10_001);
            assert_eq!(
                walker.java,
                vec![(PathBuf::from(format!("{}A.java", "d/".repeat(10_000))), false)]
            );
            assert!(walker.poms.is_empty() && walker.unreadable.is_empty());
        })
        .join()
        .unwrap();
        return;
    }
    let output = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", TEST, "--nocapture"])
        .env("SCAN_DEEP_WORKER", TEST)
        .env_remove("RUST_MIN_STACK")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "worker {}: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
}
#[test]
fn selection_names_build_directories_and_layers() {
    let root = tree(&[
        "A.java=",
        "a/A.java=",
        "a-b/B.java=",
        "a/notes.txt=",
        "a/Upper.JAVA=",
        "a/Java.jav=",
        "a/_Hidden.java=",
        "a/.Dot.java=",
        ".java=",
        ".git/G.java=",
        "vendor/V.java=",
        "node_modules/N.java=",
        "testdata/T.java=",
        "a/.hidden/H.java=",
        "a/vendor/V.java=",
        "target/classes/X.java=",
        "build/Y.java=",
        "a/build/Z.java=",
        "a/target/src/W.java=",
        "src/main/java/build/K.java=",
        "src/target/L.java=",
        "m/src/test/java/T.java=",
        "src/test/U.java=",
        "src/testing/V.java=",
        "test/W.java=",
        "x/src/test.java=",
        "dir.java/In.java=",
    ]);
    let s = select(root.path(), &[]);
    assert_eq!(
        rows(&s),
        [
            ".java . production ignored_name",
            "A.java . production",
            "a-b/B.java . production",
            "a/.Dot.java . production ignored_name",
            "a/A.java . production",
            "a/_Hidden.java . production ignored_name",
            "dir.java/In.java . production",
            "m/src/test/java/T.java . test",
            "src/main/java/build/K.java . production",
            "src/target/L.java . production",
            "src/test/U.java . test",
            "src/testing/V.java . production",
            "test/W.java . production",
            "x/src/test.java . production"
        ]
    );
    assert!(
        s.modules.is_empty()
            && s.kotlin.is_empty()
            && s.unreadable_directories.is_empty()
            && !s.boundary_unknown
    );
    assert_eq!(candidate(&s, "A.java").source.dir, ".");
}
#[test]
fn nearest_regular_pom_defines_module() {
    let root = tree(&[
        "pom.xml=",
        "C.java=",
        "x/D.java=",
        "m/pom.xml=",
        "m/B.java=",
        "m/n/pom.xml=",
        "m/n/A.java=",
        "m/n/deep/er/E.java=",
        "mm/F.java=",
        "p/pom.xml/keep=",
        "p/pom.xml/In.java=",
        "p/G.java=",
        "q/target/pom.xml -> ../../pom.xml",
        "q/H.java=",
        ".hidden/pom.xml|",
    ]);
    let s = select(root.path(), &[]);
    assert_eq!(
        rows(&s),
        [
            "C.java . production",
            "m/B.java m production",
            "m/n/A.java m/n production",
            "m/n/deep/er/E.java m/n production",
            "mm/F.java . production",
            "p/G.java . production",
            "p/pom.xml/In.java . production",
            "q/H.java . production",
            "x/D.java . production"
        ]
    );
    assert!(!s.boundary_unknown);
    for pom in ["m/pom.xml -> ../real.xml", "m/pom.xml -> gone", "m/pom.xml -> ../d", "m/pom.xml|"]
    {
        let root = tree(&["real.xml=", "d/", "m/A.java=", pom]);
        let s = select(root.path(), &[]);
        assert!(s.boundary_unknown);
        assert_eq!(candidate(&s, "m/A.java").source.module, ".");
    }
}
#[test]
fn symlinks_are_excluded_and_never_traversed() {
    let root = tree(&[
        "real/A.java=",
        "link.java -> real/A.java",
        "dangling.java -> gone",
        "_l.java -> real/A.java",
        "linkdir -> real",
        "dirlink.java -> real",
    ]);
    let s = select(root.path(), &[]);
    assert_eq!(
        rows(&s),
        [
            "_l.java . production ignored_name",
            "dangling.java . production symlink",
            "dirlink.java . production symlink",
            "link.java . production symlink",
            "real/A.java . production"
        ]
    );
    assert_eq!(s.load(candidate(&s, "link.java")).reason, Some(Reason::Symlink));
}
#[test]
fn unreadable_files_and_directories_inside_and_outside_scope() {
    let root = tree(&[
        "m1/pom.xml=",
        "m1/a/A.java=",
        "m1/a/Bad.java=",
        "m1/closed/B.java=",
        "m2/pom.xml=",
        "m2/b/C.java=",
        "m2/b/Bad.java=",
        "m2/closed/D.java=",
        "m1x/E.java=",
        "F.java=",
    ]);
    let _guards: Vec<_> = ["m1/a/Bad.java", "m1/closed", "m2/b/Bad.java", "m2/closed"]
        .iter()
        .map(|n| unreadable(root.path(), n, 0))
        .collect();
    let s = select(root.path(), &["m1"]);
    assert_eq!(
        rows(&s),
        [
            "F.java . production outside",
            "m1/a/A.java m1 production",
            "m1/a/Bad.java m1 production",
            "m1x/E.java . production outside",
            "m2/b/Bad.java m2 production outside",
            "m2/b/C.java m2 production outside"
        ]
    );
    assert_eq!(s.unreadable_directories, ["m1/closed", "m2/closed"]);
    for name in ["m1/a/Bad.java", "m2/b/Bad.java"] {
        assert_eq!(s.load(candidate(&s, name)).reason, Some(Reason::ReadError));
    }
    assert_eq!(s.load(candidate(&s, "m1/a/A.java")).content, Some(vec![]));
}
#[test]
fn unreadable_root_and_directory_without_search_right() {
    let root = tree(&["d/A.java=class A {}", "d/sub/B.java="]);
    {
        let _guard = unreadable(root.path(), "d", 0o444);
        assert!(fs::read(root.path().join("d/A.java")).is_err());
        let s = select(root.path(), &[]);
        assert_eq!(rows(&s), ["d/A.java . production"]);
        assert_eq!(s.unreadable_directories, ["d/sub"]);
        assert_eq!(s.load(&s.candidates[0]).reason, Some(Reason::ReadError));
    }
    let _guard = unreadable(root.path(), ".", 0);
    let s = select(root.path(), &[]);
    assert!(s.candidates.is_empty());
    assert_eq!(s.unreadable_directories, ["."]);
}
#[test]
fn fifo_and_backslash_reasons_follow_exclusion_precedence() {
    let root = tree(&[
        "a/Pipe.java|",
        "a/src/test/java/PipeTest.java|",
        "a/_Pipe.java|",
        r"a/b\c.java=class C {}",
        r"d\e/F.java=class F {}",
        r"a/_g\h.java=",
    ]);
    let s = select(root.path(), &[]);
    for name in ["a/Pipe.java", "a/src/test/java/PipeTest.java"] {
        assert_eq!(s.load(candidate(&s, name)).reason, Some(Reason::NotRegularFile));
    }
    for name in [r"a/b\c.java", r"d\e/F.java"] {
        assert_eq!(s.load(candidate(&s, name)).reason, Some(Reason::InvalidPath));
    }
    for name in ["a/_Pipe.java", r"a/_g\h.java"] {
        assert_eq!(s.load(candidate(&s, name)).reason, Some(Reason::IgnoredName));
    }
}
#[test]
fn kotlin_includes_every_non_directory_entry_and_outside_scope() {
    let root = tree(&[
        "m/pom.xml=",
        "m/a/A.java=",
        "m/a/K.kt=",
        "o/_k.kt=",
        "o/l.kt -> ../m/a/K.kt",
        "o/pipe.kt|",
        "o/Upper.KT=",
        "o/script.kts=",
        "target/T.kt=",
        ".git/x.kt=",
        "testdata/y.kt=",
        "o/src/main/build/Z.kt=",
        "d.kt/B.java=",
        "d.kt/keep=",
    ]);
    let _guard = unreadable(root.path(), "m/a/K.kt", 0);
    for modules in [vec![], vec!["m"]] {
        let s = select(root.path(), &modules);
        assert_eq!(
            s.kotlin,
            ["m/a/K.kt", "o/_k.kt", "o/l.kt", "o/pipe.kt", "o/src/main/build/Z.kt"]
        );
    }
}
#[test]
fn load_checks_every_path_component_again() {
    for (change, reason) in [
        ("none", None),
        ("file_link", Some(Reason::Symlink)),
        ("dir_link", Some(Reason::Symlink)),
        ("ancestor_link", Some(Reason::Symlink)),
        ("fifo", Some(Reason::NotRegularFile)),
        ("directory", Some(Reason::NotRegularFile)),
        ("gone", Some(Reason::ReadError)),
        ("parent_file", Some(Reason::ReadError)),
    ] {
        let root = tree(&[
            "d/e/A.java=package inside; class A {}",
            "outside/A.java=package outside;",
            "outside/up/e/A.java=package outside;",
        ]);
        let s = select(root.path(), &[]);
        let file = root.path().join("d/e/A.java");
        match change {
            "file_link" => {
                fs::remove_file(&file).unwrap();
                symlink("../../outside/A.java", &file).unwrap();
            }
            "dir_link" => {
                fs::rename(root.path().join("d/e"), root.path().join("d/old")).unwrap();
                symlink("../outside", root.path().join("d/e")).unwrap();
            }
            "ancestor_link" => {
                fs::rename(root.path().join("d"), root.path().join("old")).unwrap();
                symlink("outside/up", root.path().join("d")).unwrap();
            }
            "fifo" => {
                fs::remove_file(&file).unwrap();
                fifo(&file);
            }
            "directory" => {
                fs::remove_file(&file).unwrap();
                fs::create_dir(&file).unwrap();
            }
            "gone" => {
                fs::remove_file(&file).unwrap();
            }
            "parent_file" => {
                fs::rename(root.path().join("d/e"), root.path().join("d/old")).unwrap();
                fs::write(root.path().join("d/e"), "x").unwrap();
            }
            _ => {}
        }
        let loaded = s.load(candidate(&s, "d/e/A.java"));
        assert_eq!(loaded.reason, reason, "{change}");
        assert_eq!(
            loaded.content,
            if reason.is_none() { Some(b"package inside; class A {}".to_vec()) } else { None }
        );
    }
    let root = tree(&["a/Pipe.java|"]);
    let s = select(root.path(), &[]);
    fs::remove_file(root.path().join("a/Pipe.java")).unwrap();
    fs::write(root.path().join("a/Pipe.java"), "class Pipe {}").unwrap();
    assert_eq!(s.load(&s.candidates[0]).content, Some(b"class Pipe {}".to_vec()));
}
#[test]
fn modules_are_validated_normalized_sorted_and_scoped() {
    let root = tree(&[
        "pom.xml=",
        "m/pom.xml=",
        "m/A.java=",
        "m/n/pom.xml=",
        "m/n/N.java=",
        "m2/pom.xml=",
        "empty/pom.xml=",
        "nopom/A.java=",
        "file.txt=",
        "link -> m",
        "under/link -> ../m",
        "under/m/pom.xml=",
        ".hidden/m/pom.xml=",
        "vendor/m/pom.xml=",
        "x/testdata/pom.xml=",
        "target/m/pom.xml=",
        "build/pom.xml=",
        "src/build/pom.xml=",
        "pomdir/pom.xml/keep=",
        "pomlink/pom.xml -> ../pom.xml",
        "pomfifo/pom.xml|",
        r"b\s/pom.xml=",
    ]);
    for module in [
        "",
        ".",
        "./",
        "m/..",
        "..",
        "../x",
        "gone",
        "nopom",
        "file.txt",
        "link",
        "under/link",
        ".hidden/m",
        "vendor/m",
        "x/testdata",
        "target/m",
        "build",
        "pomdir",
        "pomlink",
        "pomfifo",
        r"b\s",
        "m\0",
    ] {
        assert_eq!(
            walk(root.path(), &["m".into(), module.into()]).unwrap_err().code,
            ErrorCode::InvalidModule,
            "{module}"
        );
    }
    for (modules, want) in [
        (vec!["m2", "m", "empty"], vec!["empty", "m", "m2"]),
        (vec!["m", "./m/", "m/n/.."], vec!["m"]),
        (vec!["m/n", "m"], vec!["m", "m/n"]),
        (vec!["src/build"], vec!["src/build"]),
        (vec!["under/m"], vec!["under/m"]),
    ] {
        assert_eq!(select(root.path(), &modules).modules, want);
    }
    let alias = tree(&[]);
    symlink(root.path(), alias.path().join("alias")).unwrap();
    let s = walk(
        alias.path().join("alias"),
        &[
            alias.path().join("alias/m").to_str().unwrap().into(),
            root.path().join("m2").to_str().unwrap().into(),
        ],
    )
    .unwrap();
    assert_eq!(s.modules, ["m", "m2"]);
    let s = select(root.path(), &["m/n", "m2"]);
    for c in &s.candidates {
        assert_eq!(
            c.in_scope,
            c.source.path.starts_with("m/n/") || c.source.path.starts_with("m2/")
        );
    }
    for bad in [PathBuf::new(), root.path().join("gone"), root.path().join("file.txt")] {
        assert_eq!(walk(bad, &[]).unwrap_err().code, ErrorCode::InvalidRoot);
    }
}
#[test]
fn load_generated_and_outside_headers() {
    let root = tree(&[
        "m/pom.xml=",
        "o/pom.xml=",
        "m/Plain.java=package a; class Plain {}",
        "m/Empty.java=",
        "m/Gen.java=// Code generated x DO NOT EDIT\npackage g.h; class Gen {}",
        "m/Unclear.java=// Code generated x DO NOT EDIT\n@Deprecated package g;",
        "m/Default.java=@Generated class G {}",
        "o/Clear.java=package b.c; class Broken {(",
        "o/Unclear.java=@Deprecated package b;",
        "o/Default.java=class D {}",
        "o/Gen.java=// Code generated x DO NOT EDIT\npackage b.gen;",
        "o/Pipe.java|",
    ]);
    let s = select(root.path(), &["m"]);
    for (path, reason, header, content) in [
        ("m/Plain.java", None, "", Some("package a; class Plain {}")),
        ("m/Empty.java", None, "", Some("")),
        ("m/Gen.java", Some(Reason::GeneratedFile), "g.h", None),
        ("m/Unclear.java", Some(Reason::GeneratedFile), "", None),
        ("m/Default.java", Some(Reason::GeneratedFile), "", None),
        ("o/Clear.java", None, "b.c", None),
        ("o/Unclear.java", None, "", Some("@Deprecated package b;")),
        ("o/Default.java", None, "", Some("class D {}")),
        ("o/Gen.java", Some(Reason::GeneratedFile), "b.gen", None),
        ("o/Pipe.java", Some(Reason::NotRegularFile), "", None),
    ] {
        assert_eq!(
            s.load(candidate(&s, path)),
            Loaded {
                reason,
                header_package: header.into(),
                content: content.map(|s| s.as_bytes().to_vec())
            },
            "{path}"
        );
    }
    let s = select(root.path(), &[]);
    assert!(s.load(candidate(&s, "o/Clear.java")).content.is_some());
}
#[test]
fn load_from_many_workers() {
    let entries: Vec<_> = (0..40).map(|i| format!("a/F{i:02}.java=class F{i:02} {{}}")).collect();
    let root = tree(&entries.iter().map(String::as_str).collect::<Vec<_>>());
    let s = select(root.path(), &[]);
    assert_eq!(s.candidates.len(), 40);
    std::thread::scope(|scope| {
        let threads: Vec<_> = s.candidates.iter().map(|c| scope.spawn(|| s.load(c))).collect();
        for (i, t) in threads.into_iter().enumerate() {
            assert_eq!(
                t.join().unwrap().content.unwrap(),
                format!("class F{i:02} {{}}").as_bytes()
            );
        }
    });
}

#[test]
fn unsupported_encoding_is_checked_after_selection_but_before_kotlin() {
    let bad = OsString::from_vec(b"bad\xff".to_vec());
    for (mode, unsupported) in [
        ("java", true),
        ("excluded", true),
        ("directory_java", true),
        ("kotlin", true),
        ("unreadable", true),
        ("java_kotlin", true),
        ("other", false),
        ("empty_directory", false),
        ("build", false),
    ] {
        let mut w = Walker::default();
        w.walk(Path::new("."), &mut |dir| {
            let entry = |name: OsString, kind| Entry { name, kind };
            let raw = |suffix: &[u8]| {
                let mut b = b"bad\xff".to_vec();
                b.extend_from_slice(suffix);
                OsString::from_vec(b)
            };
            let mut entries = vec![];
            let mut failed = false;
            if dir == Path::new(".") {
                entries = match mode {
                    "java" => vec![entry(raw(b".java"), EntryKind::Regular)],
                    "excluded" => vec![entry(
                        OsString::from_vec(b"_bad\xff.java".to_vec()),
                        EntryKind::Regular,
                    )],
                    "directory_java" | "unreadable" | "empty_directory" => {
                        vec![entry(bad.clone(), EntryKind::Directory)]
                    }
                    "kotlin" => vec![entry(raw(b".kt"), EntryKind::Regular)],
                    "java_kotlin" => vec![
                        entry("K.kt".into(), EntryKind::Regular),
                        entry(raw(b".java"), EntryKind::Regular),
                    ],
                    "other" => vec![
                        entry(raw(b".txt"), EntryKind::Regular),
                        entry("A.java".into(), EntryKind::Regular),
                    ],
                    "build" => vec![entry("target".into(), EntryKind::Directory)],
                    _ => unreachable!(),
                };
            } else if mode == "unreadable" {
                failed = true;
            } else {
                entries.push(entry(
                    if mode == "empty_directory" {
                        "notes.txt".into()
                    } else if mode == "build" {
                        raw(b".java")
                    } else {
                        "A.java".into()
                    },
                    EntryKind::Regular,
                ));
            }
            Directory { entries, failed }
        });
        let result = w.selection(PathBuf::new(), vec![]);
        if unsupported {
            assert_eq!(result.unwrap_err().code, ErrorCode::UnsupportedPathEncoding, "{mode}");
        } else {
            result.unwrap();
        }
    }
}
#[test]
fn unsupported_encoding_on_disk_when_supported() {
    let root = tree(&["A.java="]);
    let bad = root.path().join(OsString::from_vec(b"bad\xff.java".to_vec()));
    match fs::write(bad, []) {
        Ok(()) => {
            assert_eq!(walk(root.path(), &[]).unwrap_err().code, ErrorCode::UnsupportedPathEncoding)
        }
        Err(e) => eprintln!(
            "file system refuses non-UTF-8 names: {e}; injected directory tests cover this case"
        ),
    }
}
#[test]
fn directory_failures_in_build_directories_are_preserved() {
    let root = tree(&["target/closed/A.java=", "A.java="]);
    let _guard = unreadable(root.path(), "target/closed", 0);
    let s = select(root.path(), &[]);
    assert_eq!(s.unreadable_directories, ["target/closed"]);
    assert_eq!(rows(&s), ["A.java . production"]);
}
#[test]
fn partial_directory_listing_preserves_entries() {
    let mut w = Walker::default();
    w.walk(Path::new("."), &mut |_| Directory {
        entries: vec![Entry { name: "A.java".into(), kind: EntryKind::Regular }],
        failed: true,
    });
    let s = w.selection(PathBuf::new(), vec![]).unwrap();
    assert_eq!(s.unreadable_directories, ["."]);
    assert_eq!(rows(&s), ["A.java . production"]);
}
#[test]
fn reasons_distinguish_exclusion_from_failure() {
    for (reason, want) in [
        (Reason::IgnoredName, true),
        (Reason::Symlink, true),
        (Reason::GeneratedFile, true),
        (Reason::InvalidPath, false),
        (Reason::NotRegularFile, false),
        (Reason::ReadError, false),
    ] {
        assert_eq!(reason.excluded(), want);
    }
}
