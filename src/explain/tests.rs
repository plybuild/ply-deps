use super::*;
use reach::{GraphStatus, Input, Node, Ratio};
fn chain(weights: &[u64]) -> (graph::Graph, reach::Measurement) {
    let mut g = graph::Graph::default();
    let mut input =
        Input { status: GraphStatus::Complete, tolerated: false, nodes: vec![], edges: vec![] };
    for (i, &weight) in weights.iter().enumerate() {
        let name = i.to_string();
        let id = graph::node_id("m", &name);
        if i > 0 {
            input.edges.push(reach::Edge { from: g.packages[i - 1].id.clone(), to: id.clone() });
        }
        g.packages.push(graph::Package {
            id: id.clone(),
            name,
            module: "m".into(),
            code_lines: weight as usize,
            files: vec![format!("{i}/A.java"), format!("{i}/B.java")],
            ce: usize::from(i + 1 < weights.len()),
            ca: usize::from(i > 0),
            transitive_importers: i,
        });
        input.nodes.push(Node { id, weight, transitive_importers: i });
    }
    (g, reach::measure(&input).unwrap())
}
#[test]
fn limiting_term_and_points_follow_the_scale() {
    for (weights, expected) in [
        (vec![10000], LimitedBy::Own),
        (vec![4000; 3], LimitedBy::Both),
        (vec![8000, 4000, 4000], LimitedBy::Own),
        (vec![4000; 4], LimitedBy::Importers),
    ] {
        let (g, result) = chain(&weights);
        let x = explain(&g, &result, None).unwrap();
        assert_eq!(x.limited_by, Some(expected));
        assert_eq!(x.slope, Some(Ratio::new(32, 3)));
        for (row, original) in x.rows.iter().zip(&result.rows) {
            assert_eq!(row.row.id, original.id);
            assert_eq!(row.row.rank, original.rank);
            assert_eq!(row.own_points, Some(original.own_term * x.slope.unwrap()));
            assert_eq!(row.importers_points, Some(original.importers_term * x.slope.unwrap()));
            assert_eq!(row.files, 2);
        }
    }
}
#[test]
fn flat_scale_has_zero_points_and_no_limiting_term() {
    let (mut g, _) = chain(&[1000; 10]);
    let nodes = g
        .packages
        .iter_mut()
        .map(|p| {
            p.transitive_importers = 0;
            Node { id: p.id.clone(), weight: 1000, transitive_importers: 0 }
        })
        .collect();
    let result = reach::measure(&Input {
        status: GraphStatus::Complete,
        tolerated: false,
        nodes,
        edges: vec![],
    })
    .unwrap();
    let x = explain(&g, &result, None).unwrap();
    assert_eq!(result.r, Some(Ratio::new(1, 10)));
    assert_eq!(x.limited_by, Some(LimitedBy::None));
    assert_eq!(x.slope, Some(Ratio::default()));
    for row in x.rows {
        assert_eq!(row.own_points, Some(Ratio::default()));
        assert_eq!(row.importers_points, Some(Ratio::default()));
    }
}
#[test]
fn small_graph_keeps_rows_without_points_and_missing_package_is_an_error() {
    let (mut g, result) = chain(&[10, 20]);
    let x = explain(&g, &result, None).unwrap();
    assert_eq!(x.limited_by, None);
    assert_eq!(x.slope, None);
    assert_eq!(x.rows.len(), 2);
    assert!(x.rows.iter().all(|r| r.own_points.is_none() && r.importers_points.is_none()));
    g.packages.pop();
    assert!(matches!(explain(&g, &result, None), Err(reach::Error::Invariant(_))));
}
#[test]
fn omission_and_unresolved_explanations_require_published_context() {
    let g = graph::Graph {
        split_packages: Some(graph::SplitPackages {
            limit: graph::Limit {
                unresolved_sites: 1,
                of_sites: 2,
                allowed_sites: 1,
                within: true,
            },
            unresolved_reasons: graph::UnresolvedReasons { star_import: 1, ..Default::default() },
            ..Default::default()
        }),
        ..Default::default()
    };
    for status in [GraphStatus::Complete, GraphStatus::Partial, GraphStatus::Unavailable] {
        for tolerated in [false, true] {
            let result =
                reach::measure(&Input { status, tolerated, nodes: vec![], edges: vec![] }).unwrap();
            let x = explain(&g, &result, Some(reach::Omitted { files: 1, of_files: 2 })).unwrap();
            let published =
                status == GraphStatus::Complete || (status == GraphStatus::Partial && tolerated);
            assert_eq!(x.omitted.is_some(), published);
            assert_eq!(x.unresolved.is_some(), published);
            if let Some(u) = x.unresolved {
                assert_eq!((u.sites, u.of_sites, u.reasons.star_import), (1, 2, 1));
            }
            assert!(x.rows.is_empty());
        }
    }
}
#[test]
fn truncation_preserves_order_and_full_totals() {
    for limit in [0, 1, 2, 3, 4, 1000000] {
        let list = truncate(&[3, 1, 2], limit);
        assert_eq!(list.items, &[3, 1, 2][..limit.min(3)]);
        assert_eq!(list.total, 3);
        assert_eq!(list.truncated, limit < 3);
    }
    let list = truncate::<usize>(&[], 10);
    assert!(list.items.is_empty());
    assert_eq!(list.total, 0);
    assert!(!list.truncated);
}
