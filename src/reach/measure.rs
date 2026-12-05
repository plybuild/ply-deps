use std::collections::HashMap;
use std::fmt;

use super::ratio::Ratio;
use super::scale::{TARGET, scale};

/// The smallest T that gets a D.
pub const MINIMUM_CODE_LINES: u64 = 10_000;

/// The largest T. With it T² is below 2⁶², so every numerator over the
/// denominator T² fits in a u64.
pub const MAX_CODE_LINES: u64 = (1 << 31) - 1;

/// The status of the package graph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GraphStatus {
    Complete,
    Partial,
    Unavailable,
}

/// The status of the dependency part (R-DEP).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Measured,
    NotApplicable,
    Unavailable,
}

impl Status {
    /// The status as the document writes it.
    pub fn as_str(self) -> &'static str {
        match self {
            Status::Measured => "measured",
            Status::NotApplicable => "not_applicable",
            Status::Unavailable => "unavailable",
        }
    }
}

// The reasons of the dependency part (R-DEP).
pub const REASON_BELOW_MINIMUM_SIZE: &str = "below_minimum_size";
pub const REASON_PARTIAL: &str = "package_dependencies_partial";
pub const REASON_UNAVAILABLE: &str = "package_dependencies_unavailable";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// T is above `MAX_CODE_LINES`: input_too_large.
    InputTooLarge,
    /// The input contradicts itself (R-CHECK): internal_error.
    Invariant(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Error::InputTooLarge => write!(f, "more than {MAX_CODE_LINES} code lines"),
            Error::Invariant(what) => write!(f, "broken invariant: {what}"),
        }
    }
}

impl std::error::Error for Error {}

/// One package of the graph. `transitive_importers` is the graph's own count
/// of the nodes that reach the node; `measure` checks it against the edges.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    /// Code lines.
    pub weight: u64,
    pub transitive_importers: usize,
}

/// One production edge: `from` imports `to`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edge {
    pub from: String,
    pub to: String,
}

/// The graph as reach sees it.
#[derive(Clone, Debug)]
pub struct Input {
    pub status: GraphStatus,
    /// Every reason of a partial graph is tolerated:
    /// package_dependencies_partial by R-OMIT and split_package by the limit
    /// for unresolved references. It is read only when the status is partial.
    pub tolerated: bool,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
}

/// What the numbers are calculated over.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Context {
    pub packages: usize,
    pub production_edges: usize,
    pub t: u64,
}

/// One package with its terms of R-REACH.
#[derive(Clone, Debug)]
pub struct Row {
    /// Counts from 1 in the order of the rows.
    pub rank: usize,
    pub id: String,
    pub weight: u64,
    pub share: Ratio,
    pub reach: Ratio,
    pub cost: Ratio,
    /// cost/R.
    pub contribution: Ratio,
    /// The sum of cost to and including this row.
    pub cumulative_cost: Ratio,
    /// weight²/T².
    pub own_term: Ratio,
    /// weight·importer_weight/T².
    pub importers_term: Ratio,
    pub transitive_importers: usize,
    pub importer_weight: u64,
}

/// The dependency part (R-DEP). A field is None when its row of the status
/// table does not publish it: `value` and `target_met` only when measured;
/// `r`, `own`, `importers` and the rows only with T > 0; `context` unless
/// unavailable. The rows are ordered by cost descending, then by ID byte by
/// byte.
///
/// The caller's omitted and unresolved bases belong in the document exactly
/// when `context` is set.
#[derive(Clone, Debug)]
pub struct Measurement {
    pub status: Status,
    pub reasons: Vec<&'static str>,
    pub value: Option<Ratio>,
    pub target_met: Option<bool>,
    pub r: Option<Ratio>,
    pub own: Option<Ratio>,
    pub importers: Option<Ratio>,
    pub context: Option<Context>,
    pub rows: Vec<Row>,
}

/// R-DEP, R-CHECK, R-REACH and R-SCALE.
pub fn measure(input: &Input) -> Result<Measurement, Error> {
    let t = total(&input.nodes)?;
    match (input.status, input.tolerated) {
        (GraphStatus::Unavailable, _) => {
            return Ok(without_numbers(Status::Unavailable, REASON_UNAVAILABLE, None));
        }
        (GraphStatus::Partial, false) => {
            return Ok(without_numbers(Status::Unavailable, REASON_PARTIAL, None));
        }
        (GraphStatus::Partial, true) | (GraphStatus::Complete, _) => {}
    }
    let importer_weights = check(input)?;
    let context =
        Some(Context { packages: input.nodes.len(), production_edges: input.edges.len(), t });
    if t == 0 {
        return Ok(without_numbers(Status::NotApplicable, REASON_BELOW_MINIMUM_SIZE, context));
    }
    let terms = rows(&input.nodes, &importer_weights, t);
    let (status, reasons, value) = if t < MINIMUM_CODE_LINES {
        (Status::NotApplicable, vec![REASON_BELOW_MINIMUM_SIZE], None)
    } else {
        (Status::Measured, vec![], Some(scale(terms.r)))
    };
    Ok(Measurement {
        status,
        reasons,
        value,
        target_met: value.map(|d| d >= TARGET),
        r: Some(terms.r),
        own: Some(terms.own),
        importers: Some(terms.importers),
        context,
        rows: terms.rows,
    })
}

fn without_numbers(status: Status, reason: &'static str, context: Option<Context>) -> Measurement {
    Measurement {
        status,
        reasons: vec![reason],
        value: None,
        target_met: None,
        r: None,
        own: None,
        importers: None,
        context,
        rows: vec![],
    }
}

/// T = Σ w(P). The limit holds for every graph, measured or not.
fn total(nodes: &[Node]) -> Result<u64, Error> {
    let mut t = 0;
    for n in nodes {
        if n.weight > MAX_CODE_LINES - t {
            return Err(Error::InputTooLarge);
        }
        t += n.weight;
    }
    Ok(t)
}

/// R-CHECK: no node twice, every edge between two nodes, and each node's
/// transitive importers as the edges give them. It returns the importer
/// weight of each node, Σ w(Q) over the nodes Q that reach it, in node order.
fn check(input: &Input) -> Result<Vec<u64>, Error> {
    let nodes = &input.nodes;
    let mut index = HashMap::with_capacity(nodes.len());
    for (i, n) in nodes.iter().enumerate() {
        if index.insert(n.id.as_str(), i).is_some() {
            return Err(Error::Invariant(format!("package {} is listed twice", n.id)));
        }
    }
    // direct[p] holds the nodes with an edge to p.
    let mut direct = vec![Vec::new(); nodes.len()];
    for e in &input.edges {
        let (Some(&from), Some(&to)) = (index.get(e.from.as_str()), index.get(e.to.as_str()))
        else {
            return Err(Error::Invariant(format!(
                "edge {} → {} leaves the packages",
                e.from, e.to
            )));
        };
        direct[to].push(from);
    }
    let mut weights = vec![0; nodes.len()];
    // seen[q] == p + 1 says that the walk from p has visited q.
    let mut seen = vec![0; nodes.len()];
    let mut stack = Vec::new();
    for (p, n) in nodes.iter().enumerate() {
        let mut count = 0;
        seen[p] = p + 1;
        stack.push(p);
        while let Some(current) = stack.pop() {
            for &q in &direct[current] {
                if seen[q] != p + 1 {
                    seen[q] = p + 1;
                    count += 1;
                    weights[p] += nodes[q].weight;
                    stack.push(q);
                }
            }
        }
        if count != n.transitive_importers {
            return Err(Error::Invariant(format!(
                "package {} has transitive_importers {}, but the edges give {count}",
                n.id, n.transitive_importers
            )));
        }
    }
    Ok(weights)
}

/// The rows with R, own and importers (R-REACH).
struct Terms {
    rows: Vec<Row>,
    r: Ratio,
    own: Ratio,
    importers: Ratio,
}

/// R-REACH for T > 0. Every term has the denominator T², and its numerator is
/// at most T².
fn rows(nodes: &[Node], importer_weights: &[u64], t: u64) -> Terms {
    // Each node with the numerator of its cost: w·(w + importer weight).
    let mut costs: Vec<(usize, u64)> = nodes
        .iter()
        .zip(importer_weights)
        .enumerate()
        .map(|(i, (n, importer_weight))| (i, n.weight * (n.weight + importer_weight)))
        .collect();
    costs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| nodes[a.0].id.cmp(&nodes[b.0].id)));
    let t2 = t * t;
    let sum: u64 = costs.iter().map(|(_, cost)| cost).sum();
    let (mut cumulative, mut own_sum, mut importers_sum) = (0, 0, 0);
    let rows = costs
        .iter()
        .enumerate()
        .map(|(i, &(node, cost))| {
            let (n, importer_weight) = (&nodes[node], importer_weights[node]);
            cumulative += cost;
            own_sum += n.weight * n.weight;
            importers_sum += n.weight * importer_weight;
            Row {
                rank: i + 1,
                id: n.id.clone(),
                weight: n.weight,
                share: fraction(n.weight, t),
                reach: fraction(n.weight + importer_weight, t),
                cost: fraction(cost, t2),
                contribution: fraction(cost, sum),
                cumulative_cost: fraction(cumulative, t2),
                own_term: fraction(n.weight * n.weight, t2),
                importers_term: fraction(n.weight * importer_weight, t2),
                transitive_importers: n.transitive_importers,
                importer_weight,
            }
        })
        .collect();
    Terms {
        rows,
        r: fraction(sum, t2),
        own: fraction(own_sum, t2),
        importers: fraction(importers_sum, t2),
    }
}

fn fraction(numerator: u64, denominator: u64) -> Ratio {
    Ratio::new(numerator.into(), denominator.into())
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use super::*;

    /// A complete graph from text: the packages as `id=lines` and the edges
    /// as `from>to`, separated by spaces. Each node gets the count of
    /// transitive importers that follows from the edges, which `measure`
    /// checks (R-CHECK); the count is found here by a depth-first walk, not by
    /// the code under test.
    fn graph_of(weights: &str, edges: &str) -> Input {
        let pairs = |text, separator| -> Vec<(&str, &str)> {
            let items = str::split_whitespace(text);
            items.map(|item| item.split_once(separator).unwrap()).collect()
        };
        let edges = pairs(edges, '>');
        let mut importers: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (from, to) in &edges {
            importers.entry(to).or_default().push(from);
        }
        fn visit<'a>(
            p: &str,
            id: &str,
            importers: &BTreeMap<&str, Vec<&'a str>>,
            seen: &mut BTreeSet<&'a str>,
        ) {
            for q in importers.get(p).into_iter().flatten() {
                if *q != id && seen.insert(q) {
                    visit(q, id, importers, seen);
                }
            }
        }
        let weights: BTreeMap<&str, &str> = pairs(weights, '=').into_iter().collect();
        let nodes = weights.iter().map(|(id, weight)| {
            let mut seen = BTreeSet::new();
            visit(id, id, &importers, &mut seen);
            Node {
                id: id.to_string(),
                weight: weight.parse().unwrap(),
                transitive_importers: seen.len(),
            }
        });
        Input {
            status: GraphStatus::Complete,
            tolerated: false,
            nodes: nodes.collect(),
            edges: edges.iter().map(|(from, to)| edge(from, to)).collect(),
        }
    }

    fn edge(from: &str, to: &str) -> Edge {
        Edge { from: from.to_string(), to: to.to_string() }
    }

    /// `measure` for a graph that must give every number.
    fn measured(input: &Input) -> Measurement {
        let got = measure(input).unwrap();
        assert!(
            got.value.is_some()
                && got.target_met.is_some()
                && got.r.is_some()
                && got.own.is_some()
                && got.importers.is_some()
                && got.context.is_some()
                && got.rows.len() == input.nodes.len(),
            "a number is missing: {got:?}"
        );
        got
    }

    fn exact(r: Option<Ratio>) -> String {
        r.map_or("null".to_string(), Ratio::exact)
    }

    /// The tree of the golden case 01-reach-hand: cmd → core → base ← tool.
    fn hand_tree() -> Input {
        graph_of(
            "1:.:cmd=2000 1:.:core=6000 1:.:base=1000 1:.:tool=2000",
            "1:.:cmd>1:.:core 1:.:core>1:.:base 1:.:tool>1:.:base",
        )
    }

    // R-REACH, R-SCALE and R-DEP on the hand-calculated tree.
    #[test]
    fn hand_calculated_tree() {
        let got = measured(&hand_tree());
        assert_eq!((got.status, got.reasons.len()), (Status::Measured, 0));
        assert_eq!(got.context, Some(Context { packages: 4, production_edges: 3, t: 11000 }));
        let (r, own, importers) = (got.r.unwrap(), got.own.unwrap(), got.importers.unwrap());
        assert_eq!((r.exact().as_str(), r.percent().as_str()), ("67/121", "55.4"));
        assert_eq!((own.exact().as_str(), own.percent().as_str()), ("45/121", "37.2"));
        assert_eq!((importers.exact().as_str(), importers.percent().as_str()), ("2/11", "18.2"));
        let d = got.value.unwrap();
        assert_eq!((d.exact().as_str(), d.score().as_str()), ("697/121", "5.7"));
        assert_eq!(got.target_met, Some(false));
        // id, rank, weight, share, reach, cost, contribution, cumulative
        // cost, own term, importers term, transitive importers, importer weight.
        let want = [
            "1:.:core 1 6000 6/11 8/11 48/121 48/67 48/121 36/121 12/121 1 2000",
            "1:.:base 2 1000 1/11 1/1 1/11 11/67 59/121 1/121 10/121 3 10000",
            "1:.:cmd 3 2000 2/11 2/11 4/121 4/67 63/121 4/121 0/1 0 0",
            "1:.:tool 4 2000 2/11 2/11 4/121 4/67 67/121 4/121 0/1 0 0",
        ];
        let have = got.rows.iter().map(|r| {
            [
                r.id.clone(),
                r.rank.to_string(),
                r.weight.to_string(),
                r.share.exact(),
                r.reach.exact(),
                r.cost.exact(),
                r.contribution.exact(),
                r.cumulative_cost.exact(),
                r.own_term.exact(),
                r.importers_term.exact(),
                r.transitive_importers.to_string(),
                r.importer_weight.to_string(),
            ]
            .join(" ")
        });
        assert_eq!(have.collect::<Vec<_>>(), want);
    }

    // R-REACH on graphs with known answers: merged, split and chained
    // packages, a cycle, and a package reached along two paths.
    #[test]
    fn reach_over_graph_shapes() {
        const SPLIT: &str = "cmd=2000 core1=3000 core2=3000 base=1000 tool=2000";
        #[rustfmt::skip]
        let cases = [
            ("core and base merged", graph_of("cmd=2000 core=7000 tool=2000", "cmd>core tool>core"), "85/121", "505/121", "4.1"),
            ("cmd and tool merged", graph_of("cmd=4000 core=6000 base=1000", "cmd>core core>base cmd>base"), "87/121", "1451/363", "3.9"),
            ("one package", graph_of("all=11000", ""), "1/1", "1/1", "1.0"),
            ("a small package in between", graph_of("cmd=2000 facade=10 core=6000 base=1000 tool=2000", "cmd>facade facade>core core>base tool>base"), "670901/1212201", "20958203/3636603", "5.7"),
            ("core split in two", graph_of(SPLIT, "cmd>core1 cmd>core2 core1>base core2>base tool>base"), "49/121", "889/121", "7.3"),
            ("core split into a chain", graph_of(SPLIT, "cmd>core1 core1>core2 core2>base tool>base"), "58/121", "793/121", "6.5"),
            ("without the shared base", graph_of("cmd=2000 core=7000 tool=3000", "cmd>core"), "19/36", "163/27", "6.0"),
            // a and b reach each other and c reaches both: (5000·12000 + 5000·12000 + 2000·2000)/12000².
            ("a cycle with an importer", graph_of("a=5000 b=5000 c=2000", "a>b b>a c>a"), "31/36", "67/27", "2.4"),
            // d reaches a through b and through c: reach is 1 for a, 1/2 for b and c, 1/4 for d.
            ("two paths to one package", graph_of("a=3000 b=3000 c=3000 d=3000", "d>b d>c b>a c>a"), "9/16", "17/3", "5.6"),
        ];
        for (name, input, r, value, score) in cases {
            let got = measured(&input);
            let d = got.value.unwrap();
            assert_eq!(
                (exact(got.r).as_str(), d.exact().as_str(), d.score().as_str()),
                (r, value, score),
                "{name}"
            );
            let sum: u64 = got.rows.iter().map(|r| r.weight).sum();
            assert_eq!(got.rows.last().unwrap().cumulative_cost.exact(), r, "{name}");
            assert_eq!(sum, got.context.unwrap().t, "{name}");
        }
    }

    // R-REACH: a package that reaches another along two paths is counted once.
    #[test]
    fn transitive_importers_are_counted_once() {
        let got = measured(&graph_of("a=3000 b=3000 c=3000 d=3000", "d>b d>c b>a c>a"));
        let a = &got.rows[0];
        assert_eq!(
            (a.id.as_str(), a.transitive_importers, a.importer_weight, a.reach.exact().as_str()),
            ("a", 3, 9000, "1/1")
        );
    }

    // The order of the rows: cost descending, then ID byte by byte.
    #[test]
    fn rows_are_ordered_by_cost_then_id() {
        let got =
            measured(&graph_of("1:.:b=3000 1:.:B=3000 1:.:é=3000 1:.:a=3000 1:.:big=4000", ""));
        let ids: Vec<&str> = got.rows.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["1:.:big", "1:.:B", "1:.:a", "1:.:b", "1:.:é"]);
        let ranks: Vec<usize> = got.rows.iter().map(|r| r.rank).collect();
        assert_eq!(ranks, [1, 2, 3, 4, 5]);
    }

    // R-DEP: the status table, on both sides of the minimum size.
    #[test]
    fn status_follows_graph_and_size() {
        let complete = |weights| graph_of(weights, "");
        let partial = |weights, tolerated| Input {
            status: GraphStatus::Partial,
            tolerated,
            ..graph_of(weights, "")
        };
        let unavailable =
            |tolerated| Input { status: GraphStatus::Unavailable, tolerated, ..graph_of("", "") };
        const NO: &[&str] = &[];
        const BELOW: &[&str] = &["below_minimum_size"];
        const PARTIAL: &[&str] = &["package_dependencies_partial"];
        const UNAVAILABLE: &[&str] = &["package_dependencies_unavailable"];
        // The name, the graph, the status and the reasons, and what the row of
        // the table publishes: D, R, the context and the number of rows.
        #[rustfmt::skip]
        let cases = [
            ("complete at the minimum size", complete("a=10000"), "measured", NO, true, true, true, 1),
            ("complete above the minimum size", complete("a=6000 b=5000"), "measured", NO, true, true, true, 2),
            ("complete below the minimum size", complete("a=9999"), "not_applicable", BELOW, false, true, true, 1),
            ("complete with one code line", complete("a=1"), "not_applicable", BELOW, false, true, true, 1),
            ("complete with a package without code", complete("a=0"), "not_applicable", BELOW, false, false, true, 0),
            ("complete without packages", complete(""), "not_applicable", BELOW, false, false, true, 0),
            ("partial and tolerated at the minimum size", partial("a=10000", true), "measured", NO, true, true, true, 1),
            ("partial and tolerated below the minimum size", partial("a=9999", true), "not_applicable", BELOW, false, true, true, 1),
            ("partial and tolerated without code", partial("", true), "not_applicable", BELOW, false, false, true, 0),
            ("partial", partial("a=10000", false), "unavailable", PARTIAL, false, false, false, 0),
            ("unavailable", unavailable(false), "unavailable", UNAVAILABLE, false, false, false, 0),
            // Tolerated says nothing about a graph that is not partial.
            ("unavailable and marked tolerated", unavailable(true), "unavailable", UNAVAILABLE, false, false, false, 0),
        ];
        for (name, input, status, reasons, value, r, context, rows) in cases {
            let got = measure(&input).unwrap();
            assert_eq!((got.status.as_str(), &got.reasons[..]), (status, reasons), "{name}");
            assert_eq!(
                (got.value.is_some(), got.target_met.is_some()),
                (value, value),
                "{name}: D"
            );
            let terms = (got.r.is_some(), got.own.is_some(), got.importers.is_some());
            assert_eq!(terms, (r, r, r), "{name}: R");
            assert_eq!((got.context.is_some(), got.rows.len()), (context, rows), "{name}");
        }
        let got = measure(&graph_of("a=0 b=0", "a>b")).unwrap();
        assert_eq!(got.context, Some(Context { packages: 2, production_edges: 1, t: 0 }));
    }

    // A package without code lines is a row with cost zero when others have code.
    #[test]
    fn package_without_code_is_a_row() {
        let got = measured(&graph_of("a=10000 empty=0", "empty>a"));
        assert_eq!((got.rows.len(), exact(got.r).as_str()), (2, "1/1"));
        let (a, empty) = (&got.rows[0], &got.rows[1]);
        assert_eq!(empty.id, "empty");
        for (field, value, want) in [
            ("share", empty.share, "0/1"),
            ("reach", empty.reach, "0/1"),
            ("cost", empty.cost, "0/1"),
            ("contribution", empty.contribution, "0/1"),
            ("cumulative cost", empty.cumulative_cost, "1/1"),
        ] {
            assert_eq!(value.exact(), want, "{field}");
        }
        assert_eq!(
            (a.transitive_importers, a.importer_weight, a.reach.exact().as_str()),
            (1, 0, "1/1")
        );
    }

    // R-SCALE with graphs: R exactly at each anchor, and just above.
    #[test]
    fn reach_exactly_at_the_anchors() {
        let equal = |n, weight: u64, edges| {
            let weights: Vec<String> =
                ('a'..='z').take(n).map(|id| format!("{id}={weight}")).collect();
            graph_of(&weights.join(" "), edges)
        };
        #[rustfmt::skip]
        let cases = [
            ("ten equal packages", equal(10, 1000, ""), "1/10", "10/1", true),
            ("ten equal packages and one edge", equal(10, 1000, "a>b"), "11/100", "149/15", true),
            ("four equal packages", equal(4, 2500, ""), "1/4", "9/1", true),
            ("four equal packages and one edge", equal(4, 2500, "a>b"), "5/16", "25/3", false),
            ("twenty equal packages", equal(20, 500, ""), "1/20", "10/1", true),
        ];
        for (name, input, r, value, target_met) in cases {
            let got = measured(&input);
            let have = (exact(got.r), exact(got.value), got.target_met);
            assert_eq!(have, (r.to_string(), value.to_string(), Some(target_met)), "{name}");
        }
    }

    // T = 2 147 483 647 is measured exactly. The expected fractions are
    // calculated outside this code; T is prime, so nothing reduces.
    #[test]
    fn largest_total_is_measured_without_overflow() {
        let got = measured(&graph_of("a=2147483646 b=1", "a>b"));
        assert_eq!((got.status, got.context.unwrap().t), (Status::Measured, 2147483647));
        assert_eq!(exact(got.r), "4611686011984936963/4611686014132420609");
        assert_eq!(exact(got.own), "4611686009837453317/4611686014132420609");
        assert_eq!(exact(got.importers), "2147483646/4611686014132420609");
        assert_eq!(exact(got.value), "4611686037038912833/4611686014132420609");
        assert_eq!(got.value.unwrap().score(), "1.0");
        assert_eq!(got.r.unwrap().percent(), "100.0");
        let (a, b) = (&got.rows[0], &got.rows[1]);
        assert_eq!(a.id, "a");
        assert_eq!(a.share.exact(), "2147483646/2147483647");
        assert_eq!(a.cost.exact(), "4611686009837453316/4611686014132420609");
        assert_eq!(a.contribution.exact(), "4611686009837453316/4611686011984936963");
        assert_eq!(b.id, "b");
        assert_eq!(b.reach.exact(), "1/1");
        assert_eq!(b.cost.exact(), "1/2147483647");
        assert_eq!(b.contribution.exact(), "2147483647/4611686011984936963");
        assert_eq!(b.cumulative_cost.exact(), exact(got.r));
        assert_eq!(b.importer_weight, 2147483646);
        let one = measured(&graph_of("a=2147483647", ""));
        assert_eq!((exact(one.r).as_str(), exact(one.value).as_str()), ("1/1", "1/1"));
    }

    // T above 2 147 483 647 is input_too_large, whatever the graph's status.
    #[test]
    fn total_above_the_limit_is_too_large() {
        let with_status = |status| Input { status, ..graph_of("a=2147483648", "") };
        #[rustfmt::skip]
        let cases = [
            ("one package", graph_of("a=2147483648", "")),
            ("the sum of two packages", graph_of("a=2147483647 b=1", "")),
            ("a sum beyond 64 bits", graph_of("a=18446744073709551615 b=18446744073709551615 c=2", "")),
            ("a partial graph", with_status(GraphStatus::Partial)),
            ("an unavailable graph", with_status(GraphStatus::Unavailable)),
        ];
        for (name, input) in cases {
            assert_eq!(measure(&input).unwrap_err(), Error::InputTooLarge, "{name}");
        }
    }

    // R-CHECK: input that contradicts itself is an internal error, not a
    // number. A negative weight and an unknown status are not values of the
    // types.
    #[test]
    fn contradictory_input_is_an_internal_error() {
        let change = |f: &dyn Fn(&mut Input)| {
            let mut input = hand_tree();
            f(&mut input);
            input
        };
        let nodes = |nodes: &[(&str, usize)]| Input {
            nodes: nodes
                .iter()
                .map(|&(id, n)| Node { id: id.to_string(), weight: 0, transitive_importers: n })
                .collect(),
            ..graph_of("", "")
        };
        #[rustfmt::skip]
        let cases = [
            ("a node twice", change(&|i| i.nodes.push(i.nodes[0].clone()))),
            ("an edge from outside the nodes", change(&|i| i.edges.push(edge("1:.:gone", "1:.:base")))),
            ("an edge out of the nodes", change(&|i| i.edges.push(edge("1:.:cmd", "1:.:gone")))),
            ("too many transitive importers", change(&|i| i.nodes[0].transitive_importers += 1)),
            ("too few transitive importers", change(&|i| i.nodes[0].transitive_importers -= 1)),
            ("a contradiction without code", nodes(&[("a", 1)])),
            ("a contradiction in a tolerated graph", Input { status: GraphStatus::Partial, tolerated: true, ..nodes(&[("a", 0), ("a", 0)]) }),
        ];
        for (name, input) in cases {
            assert!(matches!(measure(&input), Err(Error::Invariant(_))), "{name}");
        }
        assert!(measure(&hand_tree()).is_ok(), "the unchanged tree");
    }

    // The same graph gives the same result with nodes and edges in another order.
    #[test]
    fn measure_does_not_depend_on_input_order() {
        let mut input = hand_tree();
        let first = measure(&input).unwrap();
        input.nodes.reverse();
        input.edges.reverse();
        let second = measure(&input).unwrap();
        assert_eq!(exact(first.r), exact(second.r));
        assert_eq!(first.rows.len(), second.rows.len());
        for (a, b) in first.rows.iter().zip(&second.rows) {
            assert_eq!((&a.id, a.cumulative_cost.exact()), (&b.id, b.cumulative_cost.exact()));
        }
    }
}
