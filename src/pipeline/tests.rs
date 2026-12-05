use super::*;
use crate::facts::{File, Parsed, Source};
use serde_json::Value;
use std::{fs, path::Path};
use tempfile::TempDir;
fn tree(entries: &[(&str, &str)]) -> TempDir {
    let base = Path::new(env!("CARGO_MANIFEST_DIR")).join(".build/tmp");
    fs::create_dir_all(&base).unwrap();
    let root = tempfile::tempdir_in(base).unwrap();
    for (path, content) in entries {
        let path = root.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    root
}
fn request(command: Command, root: &Path) -> Request {
    Request { command, root: root.into(), modules: vec![], limit: 10, workers: 3 }
}
fn json(request: &Request) -> Value {
    serde_json::from_slice(&run(request).unwrap().document).unwrap()
}
#[test]
fn size_limit_and_invariants_apply_to_both_documents() {
    for command in [Command::Measure, Command::Graph] {
        let request = request(command, Path::new("."));
        for (second, large) in [((1 << 30) - 1, false), (1 << 30, true)] {
            let file = |name: &str, weight| File {
                source: Source {
                    path: format!("{name}/A.java"),
                    module: ".".into(),
                    dir: name.into(),
                    name: "A.java".into(),
                    layer: Layer::Production,
                },
                parsed: Parsed {
                    package: name.into(),
                    top_level_types: vec!["A".into()],
                    code_lines: weight,
                    ..Default::default()
                },
            };
            let facts = Gathered {
                input: graph::Input {
                    files: vec![file("a", 1 << 30), file("b", second)],
                    ..Default::default()
                },
                production_files: 2,
                ..Default::default()
            };
            let result = render(&request, &facts);
            if large {
                assert_eq!(result.unwrap_err().code, ErrorCode::InputTooLarge);
            } else {
                let out = result.unwrap();
                if command == Command::Measure {
                    assert!(String::from_utf8_lossy(&out.document).contains("\"T\":2147483647"));
                }
            }
        }
        let g = graph::Graph {
            packages: vec![graph::Package {
                id: "1:.:a".into(),
                name: "a".into(),
                module: ".".into(),
                code_lines: 1,
                transitive_importers: 1,
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(
            document(&request, &g, &Gathered::default()).unwrap_err().code,
            ErrorCode::InternalError
        );
    }
    // Strings in document types are valid UTF-8 by construction.
}
#[test]
fn names_are_gathered_only_for_shared_packages_and_their_star_importers() {
    let root = tree(&[
        ("m1/pom.xml", ""),
        ("m2/pom.xml", ""),
        ("u/pom.xml", ""),
        ("q/pom.xml", ""),
        ("m1/p/A.java", "package p; public class A { B b; }"),
        ("m2/p/B.java", "package p; public class B { A a; }"),
        ("m2/src/test/java/p/T.java", "package p; class T { A a; }"),
        ("u/u/Star.java", "package u; import p.*; class Star { A a; }"),
        ("u/u/Single.java", "package u; import p.A; class Single { A a; Star s; }"),
        (
            "q/q/Q.java",
            "package q; import u.*; class Q { Star s; int f() { int x = 1; return x; } }",
        ),
    ]);
    let selection = scan::walk(root.path(), &[]).unwrap();
    let facts = gather(&selection, 3).unwrap();
    let readers = graph::name_readers(&facts.input);
    assert_eq!(
        readers,
        ["m1/p/A.java", "m2/p/B.java", "m2/src/test/java/p/T.java", "u/u/Star.java"]
    );
    for f in &facts.input.files {
        assert_eq!(
            !f.parsed.uses.is_empty() || !f.parsed.bindings.is_empty(),
            readers.contains(&f.source.path),
            "{}",
            f.source.path
        );
    }
    let mut all = facts.clone();
    let mut reader = crate::javafacts::Reader::new().unwrap();
    for f in &mut all.input.files {
        f.parsed = reader.read(&fs::read(root.path().join(&f.source.path)).unwrap(), true).unwrap();
        assert!(!f.parsed.uses.is_empty());
    }
    for command in [Command::Measure, Command::Graph] {
        let request = request(command, root.path());
        let got = render(&request, &facts).unwrap().document;
        assert_eq!(got, render(&request, &all).unwrap().document);
        if command == Command::Graph {
            assert!(String::from_utf8_lossy(&got).contains("\"kind\":\"use\""));
        }
    }
}
#[test]
fn omissions_count_only_non_excluded_production_files() {
    for (good, bad, omitted) in [(1, 1, true), (1, 2, false), (197, 2, false), (198, 2, true)] {
        let root = tree(&[
            ("gen/G.java", "// Code generated x DO NOT EDIT\npackage g; class G {}"),
            ("_x/_Y.java", "package x; class Y {}"),
            ("t/src/test/java/t/T.java", "package t; class T {}"),
            ("t/src/test/java/t/Bad.java", "package t; class {"),
        ]);
        for i in 0..good {
            fs::write(
                root.path().join(format!("A{i}.java")),
                format!("package p{i}; class A{i} {{}}"),
            )
            .unwrap();
        }
        for i in 0..bad {
            fs::write(root.path().join(format!("B{i}.java")), "package bad; class {").unwrap();
        }
        let d = json(&request(Command::Measure, root.path()));
        assert_eq!(d["files"]["unmeasured"]["total"], bad + 1);
        if omitted {
            assert_eq!(
                d["dependencies"]["omitted"],
                serde_json::json!({"files":bad,"of_files":good+bad})
            );
            assert_eq!(d["dependencies"]["status"], "not_applicable");
        } else {
            assert!(d["dependencies"]["omitted"].is_null());
            assert_eq!(d["dependencies"]["status"], "unavailable");
        }
    }
}
#[test]
fn module_candidates_and_kotlin_have_their_defined_precedence() {
    let root = tree(&[
        ("m/pom.xml", ""),
        ("m/M.java", "package m; class M {}"),
        ("empty/pom.xml", ""),
        ("gen/pom.xml", ""),
        ("gen/G.java", "// Code generated x DO NOT EDIT\npackage g; class G {}"),
        ("failed/pom.xml", ""),
        ("failed/F.java", "package f; class {"),
    ]);
    for (modules, valid) in [
        (vec!["m"], true),
        (vec!["m", "empty"], true),
        (vec!["failed"], true),
        (vec!["empty"], false),
        (vec!["gen"], false),
        (vec!["empty", "gen"], false),
    ] {
        let mut request = request(Command::Measure, root.path());
        request.modules = modules.into_iter().map(OsString::from).collect();
        let result = run(&request);
        if valid {
            result.unwrap();
        } else {
            assert_eq!(result.unwrap_err().code, ErrorCode::InvalidModule);
        }
    }
    fs::write(root.path().join("K.kt"), "").unwrap();
    let mut request = request(Command::Measure, root.path());
    request.modules = vec!["empty".into()];
    let d = json(&request);
    assert_eq!(d["graph"]["status"], "unavailable");
    assert_eq!(d["files"]["production"], 0);
    assert_eq!(d["files"]["unmeasured"]["total"], 0);
}
#[test]
fn module_scope_reads_outside_headers_and_falls_back_to_parsing() {
    let root = tree(&[
        ("m/pom.xml", ""),
        ("o/pom.xml", ""),
        ("q/pom.xml", ""),
        ("m/m/M.java", "package m; import o.O; import q.Q; class M {}"),
        ("o/o/O.java", "package o; public class O {}"),
        ("o/o/Broken.java", "package o; class {"),
        ("q/q/Q.java", "/* a /* b */ package q; public class Q {}"),
        ("q/q/_Hidden.java", "package q; class Hidden {}"),
    ]);
    let mut request = request(Command::Graph, root.path());
    request.modules = vec!["m".into()];
    let d = json(&request);
    assert_eq!(d["status"], "complete");
    assert_eq!(d["outside_scope_edges"][0]["to"], "1:o:o");
    assert_eq!(d["outside_scope_edges"][1]["to"], "1:q:q");
    request.command = Command::Measure;
    let d = json(&request);
    assert_eq!(d["files"]["production"], 1);
    assert_eq!(d["files"]["unmeasured"]["total"], 0);
    assert_eq!(d["dependencies"]["context"]["universe"], "jvm_module_scope");
}
#[test]
fn test_edges_do_not_contribute_to_reach() {
    let root = tree(&[
        ("a/A.java", "package a; public class A {}"),
        ("b/B.java", "package b; public class B {}"),
        ("b/src/test/java/b/BTest.java", "package b; import a.A; class BTest {}"),
        ("c/src/test/java/c/CTest.java", "package c; import a.A; class CTest {}"),
    ]);
    let d = json(&request(Command::Measure, root.path()));
    assert_eq!(d["graph"]["observed"]["test_edges"], 2);
    assert_eq!(d["dependencies"]["context"]["production_edges"], 0);
    assert_eq!(d["dependencies"]["R"]["exact"], "1/2");
}
