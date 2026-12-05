use super::Graph;
use crate::facts::Layer;
use std::collections::HashMap;

pub(super) fn measure(g: &mut Graph) {
    let nodes: HashMap<_, _> =
        g.packages.iter().enumerate().map(|(i, p)| (p.id.clone(), i)).collect();
    let mut edges = vec![];
    for edge in &g.edges {
        if edge.layer != Layer::Production {
            continue;
        }
        let (from, to) = (nodes[&edge.from], nodes[&edge.to]);
        g.packages[from].ce += 1;
        g.packages[to].ca += 1;
        edges.push((from, to));
    }
    let (transitive, components) = reachability(g.packages.len(), &edges);
    for (p, count) in g.packages.iter_mut().zip(transitive) {
        p.transitive_importers = count;
    }
    g.cyclic_components = components
        .iter()
        .map(|members| members.iter().map(|&node| g.packages[node].id.clone()).collect())
        .collect();
}

// Condense strongly connected components before traversing incoming edges.
// All nodes of a component have the same importers outside that component.
pub(super) fn reachability(n: usize, edges: &[(usize, usize)]) -> (Vec<usize>, Vec<Vec<usize>>) {
    let mut outgoing = vec![vec![]; n];
    for &(from, to) in edges {
        outgoing[from].push(to);
    }
    let (component, count) = strongly_connected(&outgoing);
    let mut size = vec![0; count];
    for &c in &component {
        size[c] += 1;
    }
    let mut importers = vec![vec![]; count];
    for &(from, to) in edges {
        let (from, to) = (component[from], component[to]);
        if from != to {
            importers[to].push(from);
        }
    }
    let mut reached = vec![0; count];
    let mut seen = vec![0; count];
    let mut stack = vec![];
    for c in 0..count {
        seen[c] = c + 1;
        stack.push(c);
        while let Some(current) = stack.pop() {
            for &d in &importers[current] {
                if seen[d] != c + 1 {
                    seen[d] = c + 1;
                    reached[c] += size[d];
                    stack.push(d);
                }
            }
        }
    }
    let mut transitive = vec![0; n];
    let mut members = vec![vec![]; count];
    for (node, &c) in component.iter().enumerate() {
        transitive[node] = reached[c] + size[c] - 1;
        if size[c] > 1 {
            members[c].push(node);
        }
    }
    members.retain(|c| !c.is_empty());
    members.sort_by_key(|c| c[0]);
    (transitive, members)
}

// Iterative Tarjan: the traversal stack is explicit even for long chains.
fn strongly_connected(outgoing: &[Vec<usize>]) -> (Vec<usize>, usize) {
    let n = outgoing.len();
    let mut index = vec![None; n];
    let mut low = vec![0; n];
    let mut component = vec![0; n];
    let mut on_stack = vec![false; n];
    let (mut next, mut count) = (0, 0);
    let mut stack = vec![];
    let mut work = vec![];
    for root in 0..n {
        if index[root].is_some() {
            continue;
        }
        work.push((root, 0));
        while let Some(&(v, edge_index)) = work.last() {
            if edge_index == 0 {
                index[v] = Some(next);
                low[v] = next;
                next += 1;
                stack.push(v);
                on_stack[v] = true;
            }
            if edge_index < outgoing[v].len() {
                let w = outgoing[v][edge_index];
                work.last_mut().unwrap().1 += 1;
                if let Some(i) = index[w] {
                    if on_stack[w] {
                        low[v] = low[v].min(i);
                    }
                } else {
                    work.push((w, 0));
                }
                continue;
            }
            if low[v] == index[v].unwrap() {
                loop {
                    let w = stack.pop().unwrap();
                    on_stack[w] = false;
                    component[w] = count;
                    if w == v {
                        break;
                    }
                }
                count += 1;
            }
            work.pop();
            if let Some(&(parent, _)) = work.last() {
                low[parent] = low[parent].min(low[v]);
            }
        }
    }
    (component, count)
}
