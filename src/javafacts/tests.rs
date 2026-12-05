use super::*;

#[test]
fn file_facts_match_reference_cases() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../testdata/facts/java.json")).unwrap();
    let mut reader = Reader::new().unwrap();
    for (index, case) in cases.as_array().unwrap().iter().enumerate() {
        let content = case["Source"]
            .as_str()
            .map(|s| s.as_bytes().to_vec())
            .unwrap_or_else(|| serde_json::from_value(case["Bytes"].clone()).unwrap());
        let result = reader.read(&content, case["Names"].as_bool().unwrap());
        if case["Error"].as_str().unwrap().is_empty() {
            assert_eq!(
                serde_json::to_value(result.unwrap()).unwrap(),
                case["Parsed"],
                "case {index}: {}",
                String::from_utf8_lossy(&content)
            );
        } else {
            assert_eq!(
                result,
                Err(Error::Parse),
                "case {index}: {}",
                String::from_utf8_lossy(&content)
            );
        }
    }
}

#[test]
#[ignore = "requires an external JSONL fact corpus in JAVAFACTS_CASES"]
fn differential_file_corpus() {
    use std::io::BufRead;
    let path = std::env::var("JAVAFACTS_CASES").unwrap();
    let input = std::io::BufReader::new(std::fs::File::open(path).unwrap());
    let mut reader = Reader::new().unwrap();
    let mut count = 0;
    for (index, line) in input.lines().enumerate() {
        let case: serde_json::Value = serde_json::from_str(&line.unwrap()).unwrap();
        let source = case["Source"].as_str().unwrap();
        let result = reader.read(source.as_bytes(), case["Names"].as_bool().unwrap());
        if case["Error"].as_str().unwrap().is_empty() {
            assert_eq!(
                serde_json::to_value(result.unwrap()).unwrap(),
                case["Parsed"],
                "case {index}"
            );
        } else {
            assert_eq!(result, Err(Error::Parse), "case {index}");
        }
        count += 1;
    }
    assert!(count > 0);
    eprintln!("compared {count} file fact sets");
}

#[test]
fn code_lines_of_a_large_file() {
    let mut source = "package core;\n\nimport base.Base;\npublic class Core {\n".to_owned();
    for i in 0..5996 {
        source.push_str(&format!("    int f{};\n", "i".repeat(i % 7 + 1)));
    }
    source.push_str("}\n");
    assert_eq!(Reader::new().unwrap().read(source.as_bytes(), true).unwrap().code_lines, 6000);
}

#[test]
fn each_worker_reuses_its_parser_after_errors_and_rewrites() {
    let sources = [
        "package a; import b.B; class A extends B { int f; }",
        "class Broken { void f( {",
        "class C { C(Object o) { int a = o instanceof R.S(int x) ? x : 0; this(a); } }",
        "",
        "package a; import b.B; class A extends B { int f; }",
    ];
    let expected: Vec<_> =
        sources.iter().map(|s| Reader::new().unwrap().read(s.as_bytes(), true)).collect();
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                let mut reader = Reader::new().unwrap();
                for _ in 0..20 {
                    for (source, want) in sources.iter().zip(&expected) {
                        assert_eq!(&reader.read(source.as_bytes(), true), want);
                    }
                }
            });
        }
    });
}

#[test]
fn facts_own_their_text_and_names_are_optional() {
    let mut content = b"package pkg; import q.R; class Abc { R field; }".to_vec();
    let mut reader = Reader::new().unwrap();
    let with = reader.read(&content, true).unwrap();
    let without = reader.read(&content, false).unwrap();
    content.fill(b'#');
    assert_eq!(with.package, "pkg");
    assert_eq!(with.top_level_types, ["Abc"]);
    assert_eq!(with.imports[0].path, "q.R");
    assert_eq!(with.uses[0].name, "R");
    assert_eq!(with.bindings[0].name, "field");
    let mut file_only = with;
    file_only.uses.clear();
    file_only.bindings.clear();
    assert_eq!(without, file_only);
}

// A stack overflow aborts the process, so exercise each worker in a child test
// process. Neither the parent nor the child increases the default thread stack.
fn on_default_worker_stack(test_name: &str, check: fn()) {
    if std::env::var("JAVAFACTS_DEEP_WORKER").as_deref() == Ok(test_name) {
        std::thread::spawn(check).join().unwrap();
        return;
    }
    let output = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test_name, "--nocapture"])
        .env("JAVAFACTS_DEEP_WORKER", test_name)
        .env_remove("RUST_MIN_STACK")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "worker {}\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn check_deep_expression(parentheses: bool) {
    let expression = if parentheses {
        format!("{}1{}", "(".repeat(10_000), ")".repeat(10_000))
    } else {
        vec!["1"; 10_000].join("+")
    };
    let source = format!("class A {{ int m() {{ return {expression}; }} }}");
    let expected = Parsed { top_level_types: vec!["A".into()], code_lines: 1, ..Parsed::default() };
    let mut reader = Reader::new().unwrap();
    for names in [false, true] {
        assert_eq!(reader.read(source.as_bytes(), names), Ok(expected.clone()));
    }
}

#[test]
fn deep_addition_on_default_worker_stack() {
    on_default_worker_stack("javafacts::tests::deep_addition_on_default_worker_stack", || {
        check_deep_expression(false)
    });
}

#[test]
fn deep_parentheses_on_default_worker_stack() {
    on_default_worker_stack("javafacts::tests::deep_parentheses_on_default_worker_stack", || {
        check_deep_expression(true)
    });
}

#[test]
fn deep_imports_on_default_worker_stack() {
    on_default_worker_stack("javafacts::tests::deep_imports_on_default_worker_stack", || {
        use crate::facts::{Import, Position};
        let package = vec!["p"; 10_000].join(".");
        let source = format!("package {package}; import {package}.B; class A {{}}");
        let start = package.len() + 10;
        let expected = Parsed {
            package: package.clone(),
            top_level_types: vec!["A".into()],
            code_lines: 1,
            imports: vec![Import {
                path: format!("{package}.B"),
                position: Position {
                    line: 1,
                    column: start + 1,
                    offset: start,
                    end_offset: start + package.len() + 10,
                },
                ..Import::default()
            }],
            ..Parsed::default()
        };
        let mut reader = Reader::new().unwrap();
        for names in [false, true] {
            assert_eq!(reader.read(source.as_bytes(), names), Ok(expected.clone()));
        }
    });
}

#[test]
fn deep_errors_and_rewrites_on_default_worker_stack() {
    on_default_worker_stack(
        "javafacts::tests::deep_errors_and_rewrites_on_default_worker_stack",
        || {
            let mut reader = Reader::new().unwrap();
            let malformed = format!(
                "class A {{ int m() {{ return {}1 2{}; }} }}",
                "(".repeat(10_000),
                ")".repeat(10_000)
            );
            for names in [false, true] {
                assert_eq!(reader.read(malformed.as_bytes(), names), Err(Error::Parse));
            }
            let expression = vec!["1"; 10_000].join("+");
            for template in [
                "class A { A() { int n = EXPR; this(); } }",
                "class A { A(Object o) { int n = EXPR; boolean b = o instanceof R.S(int v); this(n); } }",
            ] {
                let short = template.replace("EXPR", "1");
                let long = template.replace("EXPR", &expression);
                let end = template.find("EXPR").unwrap() + 1;
                let shift = |offset: &mut usize| {
                    if *offset >= end {
                        *offset += expression.len() - 1;
                    }
                };
                for names in [false, true] {
                    let mut expected = reader.read(short.as_bytes(), names).unwrap();
                    for usage in &mut expected.uses {
                        if usage.position.offset >= end {
                            usage.position.column += expression.len() - 1;
                        }
                        shift(&mut usage.position.offset);
                        shift(&mut usage.position.end_offset);
                    }
                    for binding in &mut expected.bindings {
                        shift(&mut binding.start);
                        shift(&mut binding.end);
                    }
                    assert_eq!(reader.read(long.as_bytes(), names), Ok(expected));
                }
            }
        },
    );
}
