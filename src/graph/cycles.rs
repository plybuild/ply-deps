use super::model::*;
use crate::facts::Layer;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub(super) fn describe(g: &Graph) -> Cycles {
    let mut out = Cycles::default();
    let mut component_of = HashMap::new();
    let lines: HashMap<_, _> = g.packages.iter().map(|p| (p.id.as_str(), p.code_lines)).collect();
    for members in &g.cyclic_components {
        let mut packages = members.clone();
        packages.sort();
        let mut c = Component {
            id: packages[0].clone(),
            size: packages.len(),
            packages,
            ..Component::default()
        };
        for id in &c.packages {
            component_of.insert(id.clone(), out.components.len());
            c.lines += lines.get(id.as_str()).copied().unwrap_or(0);
        }
        out.components.push(c);
    }
    if out.components.is_empty() {
        return out;
    }
    let production: HashMap<_, _> = g
        .edges
        .iter()
        .filter(|e| e.layer == Layer::Production)
        .map(|e| ((e.from.as_str(), e.to.as_str()), e))
        .collect();
    let mut rankings: Vec<HashMap<String, TopHolder>> = vec![HashMap::new(); out.components.len()];
    for edge in &g.edges {
        let (Some(&from), Some(&to)) = (component_of.get(&edge.from), component_of.get(&edge.to))
        else {
            continue;
        };
        if from != to {
            continue;
        }
        if edge.layer == Layer::Test {
            out.test_edges_in_components += 1;
            continue;
        }
        if edge.from >= edge.to {
            continue;
        }
        let Some(reverse) = production.get(&(edge.to.as_str(), edge.from.as_str())) else {
            continue;
        };
        let mut sites_by_file = HashMap::new();
        let pair = Pair {
            a: edge.from.clone(),
            b: edge.to.clone(),
            a_to_b: direction(edge, &mut sites_by_file),
            b_to_a: direction(reverse, &mut sites_by_file),
        };
        out.components[from].mutual_pairs.push(pair);
        for (file, sites) in sites_by_file {
            let h = rankings[from]
                .entry(file.clone())
                .or_insert_with(|| TopHolder { file, ..TopHolder::default() });
            h.pairs += 1;
            h.sites += sites;
        }
    }
    for (c, ranking) in out.components.iter_mut().zip(rankings) {
        c.mutual_pairs.sort_by(|a, b| (&a.a, &a.b).cmp(&(&b.a, &b.b)));
        c.top_holders = ranking.into_values().collect();
        c.top_holders.sort_by(|a, b| {
            b.pairs.cmp(&a.pairs).then(b.sites.cmp(&a.sites)).then(a.file.cmp(&b.file))
        });
    }
    out.components.sort_by(|a, b| b.size.cmp(&a.size).then(a.id.cmp(&b.id)));
    out
}

fn direction(edge: &Edge, sites_by_file: &mut HashMap<String, usize>) -> Direction {
    let mut groups: BTreeMap<(String, String), BTreeSet<usize>> = BTreeMap::new();
    for site in &edge.sites {
        let target = &site.target.path;
        groups.entry((site.path.clone(), target.clone())).or_default().insert(site.position.line);
        *sites_by_file.entry(site.path.clone()).or_default() += 1;
        if !target.is_empty() && target != &site.path {
            *sites_by_file.entry(target.clone()).or_default() += 1;
        }
    }
    Direction {
        sites: edge.sites.len(),
        holders: groups
            .into_iter()
            .map(|((from_file, to_file), lines)| Holder {
                from_file,
                to_file,
                lines: lines.into_iter().collect(),
            })
            .collect(),
    }
}
