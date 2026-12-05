use super::{
    binding::NameScope,
    build::{Builder, append_part, first_name},
    evidence::{Evidence, Local},
    model::*,
};
use crate::facts::{File, Import, Layer, NameUse};
use std::collections::{HashMap, HashSet};

type RowKey = (usize, Layer, String, ReferenceKind, String, Reason);
#[derive(Default)]
pub(super) struct SplitState {
    rows: HashMap<RowKey, UnresolvedRow>,
    uses: SplitCounts,
    unresolved_production: usize,
    unresolved_names: HashSet<String>,
    reasons: UnresolvedReasons,
}

// The reference keeps the evidence and both positions together: wildcard
// decisions use the name's position in a row but the import's position in an edge.
struct Unresolved<'a> {
    package: &'a str,
    kind: ReferenceKind,
    name: &'a str,
    reason: Reason,
    evidence: Evidence,
    position: SplitSite,
    site: Site,
}

impl Builder<'_> {
    pub fn imported(
        &mut self,
        f: &File,
        scope: &NameScope<'_>,
        from: usize,
        name: &str,
        imp: &Import,
        site: &Site,
    ) -> Vec<usize> {
        if imp.path == format!("{name}.*") {
            return self.star_imported(f, scope, from, name, site);
        }
        let class = first_name(name, &imp.path);
        let evidence = self.evidence(name, f, scope, class, None);
        let (target, reason) = evidence.outcome(from, ReferenceKind::Import);
        if target.is_none() && reason.is_none() {
            return vec![];
        }
        self.graph.split_imports.as_mut().unwrap().add(f.source.layer, target.is_some());
        if let Some(target) = target {
            return vec![target];
        }
        self.unresolved(
            f,
            from,
            Unresolved {
                package: name,
                kind: ReferenceKind::Import,
                name: class,
                reason: reason.unwrap(),
                evidence,
                position: SplitSite {
                    path: site.path.clone(),
                    line: site.position.line,
                    column: site.position.column,
                },
                site: site.clone(),
            },
        );
        vec![]
    }

    fn star_imported(
        &mut self,
        f: &File,
        scope: &NameScope<'_>,
        from: usize,
        name: &str,
        site: &Site,
    ) -> Vec<usize> {
        if f.parsed.package == name {
            self.graph.split_imports.as_mut().unwrap().add(f.source.layer, true);
            return vec![];
        }
        let mut targets = vec![];
        let (mut unsettled, mut explained) = (false, false);
        for usage in &f.parsed.uses {
            let evidence = self.evidence(name, f, scope, &usage.name, Some(usage));
            let (target, reason) = evidence.outcome(from, ReferenceKind::StarImport);
            if let Some(target) = target {
                append_part(&mut targets, target);
            } else if let Some(reason) = reason {
                unsettled = true;
                self.unresolved(
                    f,
                    from,
                    Unresolved {
                        package: name,
                        kind: ReferenceKind::StarImport,
                        name: &usage.name,
                        reason,
                        evidence,
                        position: use_position(f, usage),
                        site: site.clone(),
                    },
                );
            } else if evidence.helper && evidence.local == Local::None {
                explained = true;
            }
        }
        if targets.is_empty() && !unsettled && !explained {
            unsettled = true;
            self.unresolved(
                f,
                from,
                Unresolved {
                    package: name,
                    kind: ReferenceKind::StarImport,
                    name: "*",
                    reason: Reason::StarImport,
                    evidence: Evidence::default(),
                    position: SplitSite {
                        path: site.path.clone(),
                        line: site.position.line,
                        column: site.position.column,
                    },
                    site: site.clone(),
                },
            );
        }
        self.graph.split_imports.as_mut().unwrap().add(f.source.layer, !unsettled);
        targets.sort_by_key(|&id| &self.parts[id].id);
        targets
    }

    pub fn same_package_uses(&mut self, f: &File, from: usize) {
        let scope = NameScope::new(f);
        let package = &f.parsed.package;
        for usage in &f.parsed.uses {
            let evidence = self.evidence(package, f, &scope, &usage.name, Some(usage));
            let (target, reason) = evidence.outcome(from, ReferenceKind::Use);
            if target.is_none() && reason.is_none() {
                continue;
            }
            let mut position = usage.position.clone();
            position.end_offset = position.offset + usage.name.len();
            let site = Site {
                path: f.source.path.clone(),
                import_path: if package.is_empty() {
                    usage.name.clone()
                } else {
                    format!("{package}.{}", usage.name)
                },
                kind: SiteKind::Use,
                position,
                ..Site::default()
            };
            if let Some(target) = target {
                self.split.uses.resolved.add(f.source.layer);
                self.link(f.source.layer, from, target, site);
            } else if self.unresolved(
                f,
                from,
                Unresolved {
                    package,
                    kind: ReferenceKind::Use,
                    name: &usage.name,
                    reason: reason.unwrap(),
                    evidence,
                    position: use_position(f, usage),
                    site,
                },
            ) {
                self.split.uses.unresolved.add(f.source.layer);
            }
        }
    }

    fn unresolved(&mut self, f: &File, from: usize, reference: Unresolved<'_>) -> bool {
        let Unresolved { package, kind, name, reason, evidence, position, site } = reference;
        let index = &self.names[package];
        let possible = evidence.possible(&index.owners);
        let (mut internal, mut own) = (false, false);
        for &id in possible {
            if self.parts[id].node.is_none() {
                continue;
            }
            if id == from {
                own = true;
            } else {
                internal = true;
            }
        }
        if !internal {
            if !own {
                let edge = OutsideEdge {
                    from: self.parts[from].id.clone(),
                    class: CLASS_SPLIT_PACKAGE_MODULE.into(),
                    to_package: package.into(),
                    to_module_candidates: index.all_modules.clone(),
                    layer: f.source.layer,
                    ..OutsideEdge::default()
                };
                self.outside_edge(from, package.into(), edge, site);
            }
            return false;
        }
        let key = (from, f.source.layer, package.into(), kind, name.into(), reason);
        let row = self.split.rows.entry(key).or_insert_with(|| UnresolvedRow {
            from: self.parts[from].id.clone(),
            layer: f.source.layer,
            kind,
            package: package.into(),
            name: name.into(),
            reason,
            candidate_modules: vec![],
            sites: vec![],
        });
        row.candidate_modules.extend(possible.iter().map(|&id| self.parts[id].module.clone()));
        row.candidate_modules.sort();
        row.candidate_modules.dedup();
        row.sites.push(position);
        if f.source.layer == Layer::Production {
            self.split.unresolved_production += 1;
            self.split.unresolved_names.insert(package.into());
            self.split.reasons.add(reason);
        }
        true
    }

    pub fn finish_split(&mut self) {
        if self.graph.split_imports.is_none() {
            return;
        }
        let mut out = SplitPackages {
            names: self.names.values().filter(|n| n.owners.len() > 1).count(),
            uses: self.split.uses.clone(),
            unresolved_reasons: self.split.reasons.clone(),
            not_measured: ["inherited_member_names", "javadoc", "qualified_names_without_import"]
                .map(String::from)
                .to_vec(),
            ..SplitPackages::default()
        };
        let mut sites = 0;
        for edge in self.edges.values() {
            if edge.layer == Layer::Production {
                sites += edge.sites.len();
            }
            if edge.sites.iter().all(|s| s.kind == SiteKind::Use) {
                out.use_edges.add(edge.layer);
            }
        }
        let unresolved = self.split.unresolved_production;
        let total = sites + unresolved;
        let allowed = (total / 100).max(1);
        out.limit = Limit {
            unresolved_sites: unresolved,
            of_sites: total,
            allowed_sites: allowed,
            within: unresolved <= allowed,
        };
        out.unresolved = self.split.rows.drain().map(|(_, row)| row).collect();
        out.unresolved.sort_by(|a, b| {
            (&a.from, a.layer, &a.package, a.kind, &a.name, a.reason)
                .cmp(&(&b.from, b.layer, &b.package, b.kind, &b.name, b.reason))
        });
        self.graph.split_packages = Some(out);
        if unresolved == 0 {
            if self.graph.status == Status::Complete {
                self.graph.reasons.push(REASON_SPLIT_PACKAGE_RESOLVED.into());
            }
        } else {
            if self.graph.status == Status::Complete {
                self.graph.status = Status::Partial;
            }
            self.graph.reasons.push(REASON_SPLIT_PACKAGE.into());
            for name in self.split.unresolved_names.drain() {
                self.graph.diagnostics.push(Diagnostic {
                    code: CODE_SPLIT_PACKAGE.into(),
                    path: String::new(),
                    package: Some(name),
                });
            }
        }
    }
}

fn use_position(f: &File, usage: &NameUse) -> SplitSite {
    SplitSite {
        path: f.source.path.clone(),
        line: usage.position.line,
        column: usage.position.column,
    }
}
