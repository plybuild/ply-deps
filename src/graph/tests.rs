use super::*;
use serde::Deserialize;
use serde_json::Value;
use std::io::BufRead;

#[derive(Deserialize)]
struct Case {
    name: String,
    #[serde(default)]
    root: String,
    input: Value,
    graph: Value,
    readers: Vec<String>,
    measures: [bool; 2],
    source_only: bool,
}

// Optional sections keep null. All collection-valued fields use empty arrays;
// an undecided target is represented by an optional reason in the Rust model.
fn normalize(value: &mut Value) {
    match value {
        Value::Object(fields) => {
            for (key, value) in fields {
                if value.is_null()
                    && matches!(
                        key.as_str(),
                        "Scope"
                            | "Kotlin"
                            | "Files"
                            | "Outside"
                            | "Evidence"
                            | "TopLevelTypes"
                            | "Imports"
                            | "Uses"
                            | "Bindings"
                            | "ToModuleCandidates"
                    )
                {
                    *value = Value::Array(vec![]);
                } else if key == "Reason" && value == "" {
                    *value = Value::Null;
                }
                normalize(value);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(normalize),
        _ => {}
    }
}

fn check_case(mut case: Case) {
    normalize(&mut case.input);
    normalize(&mut case.graph);
    let input: Input = serde_json::from_value(case.input).expect(&case.name);
    if !case.root.is_empty() {
        let gathered = gather_tree(&case.root, &input.scope);
        assert_eq!(gathered, input, "independent facts: {}", case.name);
    }
    let original = input.clone();
    let graph = build(&input);
    assert_eq!(input, original, "input changed: {}", case.name);
    let actual = serde_json::to_value(&graph).unwrap();
    assert_eq!(actual, case.graph, "graph: {}", case.name);
    assert_eq!(name_readers(&input), case.readers, "name readers: {}", case.name);
    assert_eq!(
        [graph.measures_stand(false), graph.measures_stand(true)],
        case.measures,
        "measures: {}",
        case.name
    );
    assert_eq!(graph.only_source_unavailable(), case.source_only, "source only: {}", case.name);
    let readers: std::collections::HashSet<_> = case.readers.iter().collect();
    let mut stripped = input.clone();
    for file in &mut stripped.files {
        if !readers.contains(&file.source.path) {
            file.parsed.uses.clear();
            file.parsed.bindings.clear();
        }
    }
    assert_eq!(build(&stripped), graph, "selective name facts: {}", case.name);
    let mut reversed = input;
    reversed.scope.reverse();
    reversed.kotlin.reverse();
    reversed.files.reverse();
    reversed.outside.reverse();
    reversed.evidence.reverse();
    assert_eq!(build(&reversed), graph, "input order: {}", case.name);
}

#[test]
fn graph_reference_tables() {
    let cases = include_str!("../../testdata/graph-cases.jsonl");
    let mut count = 0;
    for line in cases.lines() {
        check_case(serde_json::from_str(line).unwrap());
        count += 1;
    }
    assert_eq!(count, 280);
}

#[test]
#[ignore = "requires an external graph corpus in GRAPH_CASES"]
fn differential_graph_corpus() {
    let file = std::fs::File::open(std::env::var("GRAPH_CASES").unwrap()).unwrap();
    let mut count = 0;
    for line in std::io::BufReader::new(file).lines() {
        check_case(serde_json::from_str(&line.unwrap()).unwrap());
        count += 1;
    }
    assert!(count > 0);
    println!("compared {count} graphs, name readers, status predicates and reversed inputs");
}

#[test]
fn node_ids_use_the_module_byte_length() {
    for (module, package, want) in [
        ("dao", "org.x.dao", "3:dao:org.x.dao"),
        (".", "core", "1:.:core"),
        ("m1", "", "2:m1:"),
        ("a:b", "c", "3:a:b:c"),
        ("ø", "p", "2:ø:p"),
    ] {
        assert_eq!(node_id(module, package), want);
    }
}

#[test]
fn evidence_decides_each_reference_kind() {
    use super::evidence::{
        Evidence as E,
        Local::{Certain, Uncertain},
    };
    use Reason::{
        AmbiguousDeclaration, BindingUncertain, CompetingStarImport, DeclarationNotFound,
        TargetSourceUnavailable,
    };
    use ReferenceKind::*;
    let all = &[Import, StarImport, Use][..];
    let used = &[StarImport, Use][..];
    let cases = [
        ("one visible", E { visible: vec![1], ..E::default() }, all, Some(1), None),
        (
            "two visible",
            E { visible: vec![1, 2], ..E::default() },
            all,
            None,
            Some(AmbiguousDeclaration),
        ),
        (
            "unread elsewhere",
            E { visible: vec![1], unknown: vec![2], ..E::default() },
            all,
            None,
            Some(TargetSourceUnavailable),
        ),
        (
            "unread in target",
            E { visible: vec![1], unknown: vec![1], ..E::default() },
            all,
            Some(1),
            None,
        ),
        (
            "unread in both",
            E { visible: vec![1], unknown: vec![1, 2], ..E::default() },
            all,
            None,
            Some(TargetSourceUnavailable),
        ),
        ("missing import", E::default(), &[Import], None, Some(DeclarationNotFound)),
        (
            "unread import",
            E { unknown: vec![2], ..E::default() },
            &[Import],
            None,
            Some(TargetSourceUnavailable),
        ),
        (
            "unknown use",
            E { unknown: vec![2], competing: true, local: Uncertain, ..E::default() },
            used,
            None,
            None,
        ),
        (
            "certain local",
            E { visible: vec![1], unknown: vec![2], local: Certain, ..E::default() },
            used,
            None,
            None,
        ),
        (
            "uncertain local",
            E { visible: vec![1], local: Uncertain, ..E::default() },
            used,
            None,
            Some(BindingUncertain),
        ),
        ("own alone", E { visible: vec![0], ..E::default() }, &[Use], None, None),
        (
            "own uncertain",
            E { visible: vec![0], local: Uncertain, ..E::default() },
            &[Use],
            None,
            None,
        ),
        (
            "own unread",
            E { visible: vec![0], unknown: vec![0], ..E::default() },
            &[Use],
            None,
            None,
        ),
        (
            "own and another",
            E { visible: vec![0, 1], ..E::default() },
            &[Use],
            None,
            Some(AmbiguousDeclaration),
        ),
        (
            "own and unread elsewhere",
            E { visible: vec![0], unknown: vec![1], ..E::default() },
            &[Use],
            None,
            Some(TargetSourceUnavailable),
        ),
        (
            "other and own unread",
            E { visible: vec![1], unknown: vec![0], ..E::default() },
            &[Use],
            None,
            Some(TargetSourceUnavailable),
        ),
        ("own import", E { visible: vec![0], ..E::default() }, &[Import], Some(0), None),
        ("helper alone", E { helper: true, ..E::default() }, all, None, None),
        (
            "helper visible",
            E { helper: true, visible: vec![1], ..E::default() },
            all,
            None,
            Some(AmbiguousDeclaration),
        ),
        (
            "helper unread",
            E { helper: true, unknown: vec![2], ..E::default() },
            all,
            None,
            Some(TargetSourceUnavailable),
        ),
        (
            "helper both",
            E { helper: true, visible: vec![1], unknown: vec![2], ..E::default() },
            all,
            None,
            Some(TargetSourceUnavailable),
        ),
        ("helper own", E { helper: true, visible: vec![0], ..E::default() }, &[Use], None, None),
        (
            "helper uncertain",
            E { helper: true, local: Uncertain, ..E::default() },
            used,
            None,
            None,
        ),
        (
            "competing star",
            E { visible: vec![1], competing: true, ..E::default() },
            &[StarImport],
            None,
            Some(CompetingStarImport),
        ),
        (
            "binding before star",
            E { visible: vec![1], competing: true, local: Uncertain, ..E::default() },
            &[StarImport],
            None,
            Some(BindingUncertain),
        ),
        (
            "own package before star",
            E { visible: vec![1], competing: true, ..E::default() },
            &[Use],
            Some(1),
            None,
        ),
    ];
    for (name, e, kinds, target, reason) in cases {
        for &kind in kinds {
            assert_eq!(e.outcome(0, kind), (target, reason), "{name}: {kind:?}");
        }
    }
}

#[test]
fn undecided_references_keep_every_possible_part() {
    use super::evidence::Evidence as E;
    let all = vec![0, 1, 2];
    for (e, want) in [
        (E { visible: vec![1], ..E::default() }, vec![1]),
        (E { visible: vec![0, 2], ..E::default() }, vec![0, 2]),
        (E::default(), all.clone()),
        (E { visible: vec![1], unknown: vec![2], ..E::default() }, all.clone()),
        (E { visible: vec![1], helper: true, ..E::default() }, all.clone()),
    ] {
        assert_eq!(e.possible(&all), want);
    }
}

#[test]
fn bindings_hide_uses_only_where_visible() {
    use super::binding::NameScope;
    use crate::facts::*;
    let ty = Binding {
        name: "A".into(),
        kind: BindingKind::Type,
        start: 10,
        end: 20,
        uncertain: false,
        member: false,
    };
    let var = Binding { kind: BindingKind::Variable, ..ty.clone() };
    let uncertain = Binding { uncertain: true, ..ty.clone() };
    let member = Binding { member: true, ..ty.clone() };
    let other = Binding { name: "B".into(), start: 0, end: 100, ..ty.clone() };
    for (bindings, offset, head, context, want) in [
        (vec![], 15, false, false, (false, false)),
        (vec![other], 15, false, false, (false, false)),
        (vec![ty.clone()], 10, false, false, (true, false)),
        (vec![ty.clone()], 19, false, false, (true, false)),
        (vec![ty.clone()], 9, false, false, (false, false)),
        (vec![ty.clone()], 20, false, false, (false, false)),
        (vec![var.clone()], 15, false, false, (false, false)),
        (vec![var.clone()], 15, true, false, (true, false)),
        (vec![var.clone()], 25, true, false, (false, false)),
        (vec![uncertain.clone()], 15, false, false, (false, true)),
        (vec![uncertain], 25, false, false, (false, false)),
        (vec![member.clone()], 25, false, true, (false, true)),
        (vec![member.clone()], 25, false, false, (false, false)),
        (vec![member], 15, false, true, (true, false)),
        (vec![Binding { member: true, ..var }], 25, false, true, (false, false)),
        (
            vec![ty.clone(), Binding { start: 0, end: 30, uncertain: true, ..ty }],
            15,
            false,
            false,
            (true, true),
        ),
    ] {
        let file =
            File { source: Source::default(), parsed: Parsed { bindings, ..Parsed::default() } };
        let usage = NameUse {
            name: "A".into(),
            position: Position { offset, ..Position::default() },
            expression_head: head,
            member_context: context,
        };
        assert_eq!(
            NameScope::new(&file).binding_at(&usage),
            want,
            "{:?} {usage:?}",
            file.parsed.bindings
        );
    }
}

#[test]
fn single_imports_explain_their_last_name() {
    use crate::facts::*;
    let imports = [
        ("q.A", false),
        ("B", false),
        ("q.X.C", true),
        ("D", true),
        ("q.E.*", false),
        ("q.F.*", true),
        ("q.G", false),
        ("q.X.G", true),
    ]
    .map(|(path, r#static)| Import {
        path: path.into(),
        star: path.ends_with(".*"),
        r#static,
        ..Import::default()
    })
    .to_vec();
    let file = File { source: Source::default(), parsed: Parsed { imports, ..Parsed::default() } };
    let scope = super::binding::NameScope::new(&file);
    for (name, want) in [
        ("A", (true, false)),
        ("B", (true, false)),
        ("C", (false, true)),
        ("D", (false, true)),
        ("E", (false, false)),
        ("F", (false, false)),
        ("*", (false, false)),
        ("G", (true, true)),
        ("q", (false, false)),
        ("X", (false, false)),
    ] {
        assert_eq!(
            (scope.imported.contains(name), scope.uncertain_imports.contains(name)),
            want,
            "{name}"
        );
    }
}

#[test]
fn condensed_graph_matches_transitive_closure() {
    use super::measures::reachability;
    // Fixed seed, independent Floyd-Warshall oracle. Include self and duplicate edges.
    let mut state = 312_u64;
    let mut next = |n: usize| {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as usize % n
    };
    for _ in 0..400 {
        let n = next(40);
        let mut edges = vec![];
        let mut reach = vec![vec![false; n]; n];
        if n > 0 {
            let density = next(4);
            for _ in 0..next(1 + n * density) {
                let edge = (next(n), next(n));
                edges.push(edge);
                reach[edge.0][edge.1] = true;
            }
        }
        for k in 0..n {
            for i in 0..n {
                for j in 0..n {
                    reach[i][j] |= reach[i][k] && reach[k][j];
                }
            }
        }
        let transitive: Vec<_> =
            (0..n).map(|j| (0..n).filter(|&i| i != j && reach[i][j]).count()).collect();
        let mut components = vec![];
        let mut assigned = vec![false; n];
        for i in 0..n {
            if assigned[i] {
                continue;
            }
            let group: Vec<_> = (0..n).filter(|&j| i == j || reach[i][j] && reach[j][i]).collect();
            for &j in &group {
                assigned[j] = true;
            }
            if group.len() > 1 {
                components.push(group);
            }
        }
        assert_eq!(reachability(n, &edges), (transitive, components), "{n} nodes: {edges:?}");
    }
}

#[test]
fn long_chains_and_rings_do_not_recurse() {
    let n = 10_000;
    let mut edges: Vec<_> = (0..n - 1).map(|i| (i, i + 1)).collect();
    let (counts, components) = super::measures::reachability(n, &edges);
    assert!(components.is_empty());
    assert_eq!(counts, (0..n).collect::<Vec<_>>());
    edges.push((n - 1, 0));
    let (counts, components) = super::measures::reachability(n, &edges);
    assert_eq!(counts, vec![n - 1; n]);
    assert_eq!(components, vec![(0..n).collect::<Vec<_>>()]);
}

// This harness assembles facts directly; it deliberately does not use the CLI
// pipeline. External corpus cases with a root also verify the parser boundary.
fn gather_tree(root: &str, modules: &[String]) -> Input {
    use crate::{facts::*, javafacts, scan};
    let modules: Vec<_> = modules.iter().map(std::ffi::OsString::from).collect();
    let selection = scan::walk(root, &modules).unwrap();
    let mut input = Input {
        scope: selection.modules.clone(),
        kotlin: selection.kotlin.clone(),
        selection_incomplete: !selection.unreadable_directories.is_empty(),
        boundary_unknown: selection.boundary_unknown,
        ..Input::default()
    };
    if !input.kotlin.is_empty() {
        return input;
    }
    let mut reader = javafacts::Reader::new().unwrap();
    for candidate in &selection.candidates {
        let loaded = selection.load(candidate);
        let source = candidate.source.clone();
        let outside = !candidate.in_scope;
        if let Some(reason) = loaded.reason {
            input.evidence.push(EvidenceFile {
                source,
                header_package: loaded.header_package,
                cause: if reason.excluded() { Cause::Excluded } else { Cause::Unreadable },
                outside,
            });
        } else if outside && !loaded.header_package.is_empty() {
            input.outside.push(OutsideFile {
                source,
                package: loaded.header_package,
                parsed: false,
                top_level_types: vec![],
                no_declarations: false,
            });
        } else {
            match reader.read(loaded.content.as_deref().unwrap_or_default(), !outside) {
                Ok(parsed) if !outside => input.files.push(File { source, parsed }),
                Ok(parsed) => input.outside.push(OutsideFile {
                    source,
                    package: parsed.package,
                    parsed: true,
                    top_level_types: parsed.top_level_types,
                    no_declarations: parsed.no_declarations,
                }),
                Err(javafacts::Error::Parse) => input.evidence.push(EvidenceFile {
                    source,
                    header_package: String::new(),
                    cause: Cause::Unparsed,
                    outside,
                }),
                Err(error) => panic!("{error}"),
            }
        }
    }
    input
}

fn cycle_edge(from: &str, to: &str, layer: crate::facts::Layer, lines: &[usize]) -> Edge {
    Edge {
        from: from.into(),
        to: to.into(),
        layer,
        sites: lines
            .iter()
            .map(|&line| Site {
                path: format!("{from}.java"),
                position: crate::facts::Position { line, ..Default::default() },
                target: Target { path: format!("{to}.java"), reason: None },
                ..Site::default()
            })
            .collect(),
    }
}

#[test]
fn cycles_rank_components_pairs_and_holders() {
    use crate::facts::Layer::*;
    let mut g = Graph {
        cyclic_components: vec![
            vec!["e", "d"],
            vec!["c", "b", "a"],
            vec!["z", "y", "x", "w"],
            vec!["g", "f"],
        ]
        .into_iter()
        .map(|c| c.into_iter().map(String::from).collect())
        .collect(),
        packages: [("a", 2), ("b", 3), ("c", 4)]
            .map(|(id, code_lines)| Package { id: id.into(), code_lines, ..Package::default() })
            .to_vec(),
        edges: vec![
            cycle_edge("a", "b", Production, &[9]),
            cycle_edge("b", "a", Production, &[4, 2, 2]),
            cycle_edge("a", "c", Production, &[1]),
            cycle_edge("c", "a", Production, &[1]),
            cycle_edge("d", "e", Production, &[1]),
            cycle_edge("e", "d", Production, &[1]),
            cycle_edge("f", "g", Production, &[1]),
            cycle_edge("g", "f", Production, &[1]),
            cycle_edge("w", "x", Production, &[1]),
            cycle_edge("x", "y", Production, &[1]),
            cycle_edge("y", "z", Production, &[1]),
            cycle_edge("z", "w", Production, &[1]),
            cycle_edge("b", "c", Test, &[1]),
            cycle_edge("z", "x", Test, &[1]),
            cycle_edge("a", "d", Test, &[1]),
            cycle_edge("q", "a", Test, &[1]),
        ],
        ..Graph::default()
    };
    let original = g.clone();
    let c = super::cycles::describe(&g);
    assert_eq!(g, original);
    assert_eq!(
        c.components.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
        ["w", "a", "d", "f"]
    );
    assert_eq!(c.test_edges_in_components, 2);
    assert_eq!(c.components[0].size, 4);
    assert!(c.components[0].mutual_pairs.is_empty());
    assert!(c.components[0].top_holders.is_empty());
    let component = &c.components[1];
    assert_eq!((component.lines, component.size), (9, 3));
    assert_eq!(component.packages, ["a", "b", "c"]);
    assert_eq!(
        component.top_holders,
        [("a.java", 2, 6), ("b.java", 1, 4), ("c.java", 1, 2)]
            .map(|(file, pairs, sites)| TopHolder { file: file.into(), pairs, sites })
    );
    assert_eq!(component.mutual_pairs.len(), 2);
    assert_eq!(
        component.mutual_pairs[0],
        Pair {
            a: "a".into(),
            b: "b".into(),
            a_to_b: Direction {
                sites: 1,
                holders: vec![Holder {
                    from_file: "a.java".into(),
                    to_file: "b.java".into(),
                    lines: vec![9]
                }]
            },
            b_to_a: Direction {
                sites: 3,
                holders: vec![Holder {
                    from_file: "b.java".into(),
                    to_file: "a.java".into(),
                    lines: vec![2, 4]
                }]
            },
        }
    );
    assert_eq!(component.mutual_pairs[1].b, "c");
    g.cyclic_components.reverse();
    g.packages.reverse();
    g.edges.reverse();
    for e in &mut g.edges {
        e.sites.reverse();
    }
    assert_eq!(super::cycles::describe(&g), c);
    g.cyclic_components.clear();
    assert_eq!(super::cycles::describe(&g), Cycles::default());
}

#[test]
fn cycle_holders_keep_all_distinct_lines_and_unknown_targets() {
    use crate::facts::Layer::Production;
    let mut forward = cycle_edge("a", "b", Production, &(1..=21).rev().collect::<Vec<_>>());
    for site in &mut forward.sites {
        site.target = Target { reason: Some(Reason::DeclarationNotFound), ..Target::default() };
    }
    forward.sites.push(Site {
        path: "a.java".into(),
        position: crate::facts::Position { line: 7, ..Default::default() },
        target: Target { reason: Some(Reason::StarImport), ..Target::default() },
        ..Site::default()
    });
    let g = Graph {
        cyclic_components: vec![vec!["a".into(), "b".into()]],
        edges: vec![forward, cycle_edge("b", "a", Production, &[3])],
        ..Graph::default()
    };
    let c = super::cycles::describe(&g);
    let d = &c.components[0].mutual_pairs[0].a_to_b;
    assert_eq!(d.sites, 22);
    assert_eq!(
        d.holders,
        vec![Holder {
            from_file: "a.java".into(),
            to_file: String::new(),
            lines: (1..=21).collect()
        }]
    );
    assert_eq!(
        c.components[0].top_holders,
        vec![
            TopHolder { file: "a.java".into(), pairs: 1, sites: 23 },
            TopHolder { file: "b.java".into(), pairs: 1, sites: 1 }
        ]
    );
}

#[test]
fn cycle_top_holders_rank_pairs_then_sites_then_path() {
    use crate::facts::Layer::Production;
    let site = |path: &str, line| Site {
        path: path.into(),
        position: crate::facts::Position { line, ..Default::default() },
        ..Site::default()
    };
    let edge = |from: &str, to: &str, sites| Edge {
        from: from.into(),
        to: to.into(),
        layer: Production,
        sites,
    };
    let g = Graph {
        cyclic_components: vec![vec!["a".into(), "b".into(), "c".into()]],
        edges: vec![
            edge(
                "a",
                "b",
                vec![
                    site("z.java", 1),
                    site("m.java", 1),
                    site("m.java", 2),
                    site("m.java", 3),
                    site("m.java", 4),
                    site("m.java", 5),
                    site("b.java", 1),
                    site("a.java", 1),
                ],
            ),
            edge("b", "a", vec![site("r.java", 1)]),
            edge("a", "c", vec![site("z.java", 2)]),
            edge("c", "a", vec![site("s.java", 1)]),
        ],
        ..Graph::default()
    };
    let want = [
        ("z.java", 2, 2),
        ("m.java", 1, 5),
        ("a.java", 1, 1),
        ("b.java", 1, 1),
        ("r.java", 1, 1),
        ("s.java", 1, 1),
    ]
    .map(|(file, pairs, sites)| TopHolder { file: file.into(), pairs, sites });
    assert_eq!(super::cycles::describe(&g).components[0].top_holders, want);
}
