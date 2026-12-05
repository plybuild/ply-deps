use super::{
    build::{Builder, first_name},
    model::*,
};
use crate::facts::Layer;
use std::collections::HashMap;

#[derive(Default)]
struct TargetIndex {
    declarations: HashMap<String, Vec<String>>,
    hidden: Option<bool>,
}

impl Builder<'_> {
    pub fn site_targets(&mut self) {
        let mut indexes: Vec<_> = (0..self.nodes.len()).map(|_| TargetIndex::default()).collect();
        for (f, &id) in self.files.iter().zip(&self.file_parts) {
            if f.source.layer == Layer::Test {
                continue;
            }
            let node = self.parts[id].node.unwrap();
            for (i, name) in f.parsed.top_level_types.iter().enumerate() {
                if !f.parsed.top_level_types[..i].contains(name) {
                    indexes[node]
                        .declarations
                        .entry(name.clone())
                        .or_default()
                        .push(f.source.path.clone());
                }
            }
        }
        let node_of: HashMap<_, _> =
            self.graph.packages.iter().enumerate().map(|(i, p)| (p.id.clone(), i)).collect();
        let mut edges = std::mem::take(&mut self.graph.edges);
        for edge in &mut edges {
            let node = node_of[&edge.to];
            for site in &mut edge.sites {
                site.target = self.target(&mut indexes[node], node, &site.import_path);
                let counts = &mut self.graph.site_targets;
                counts.sites.add(edge.layer);
                if site.target.resolved() {
                    counts.resolved.add(edge.layer);
                    continue;
                }
                counts.unresolved.add(edge.layer);
                match site.target.reason.unwrap() {
                    Reason::AmbiguousDeclaration => counts.reasons.ambiguous_declaration += 1,
                    Reason::DeclarationNotFound => counts.reasons.declaration_not_found += 1,
                    Reason::StarImport => counts.reasons.star_import += 1,
                    Reason::TargetSourceUnavailable => {
                        counts.reasons.target_source_unavailable += 1
                    }
                    _ => unreachable!("target resolution has four unresolved reasons"),
                }
            }
        }
        self.graph.edges = edges;
    }

    fn target(&self, index: &mut TargetIndex, node: usize, import_path: &str) -> Target {
        let name = first_name(&self.parts[self.nodes[node]].name, import_path);
        let reason = if name == "*" {
            Reason::StarImport
        } else {
            match index.declarations.get(name).map(Vec::as_slice).unwrap_or_default() {
                [] => {
                    if *index.hidden.get_or_insert_with(|| self.hidden_sources(node)) {
                        Reason::TargetSourceUnavailable
                    } else {
                        Reason::DeclarationNotFound
                    }
                }
                [path] => return Target { path: path.clone(), reason: None },
                _ => Reason::AmbiguousDeclaration,
            }
        };
        Target { path: String::new(), reason: Some(reason) }
    }

    fn hidden_sources(&self, node: usize) -> bool {
        let p = &self.parts[self.nodes[node]];
        self.production_evidence.iter().any(|e| {
            (e.source.module == p.module
                && (e.header_package.is_empty() || e.header_package == p.name))
                || self.in_package(e, &e.header_package, &p.name)
        }) || self.input.outside.iter().any(|o| {
            o.source.layer != Layer::Test && o.source.module == p.module && o.package == p.name
        })
    }
}
