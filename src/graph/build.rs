use super::{binding::NameScope, model::*, split::SplitState};
use crate::facts::{EvidenceFile, File, Import, Layer};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Build a complete, deterministic graph without modifying the input.
pub fn build(input: &Input) -> Graph {
    let mut scope = input.scope.clone();
    scope.sort();
    scope.dedup();
    let mut graph = Graph {
        outside_scope_edges: (!scope.is_empty()).then(Vec::new),
        scope,
        ..Graph::default()
    };
    if super::status::kotlin_stops(&mut graph, input)
        || input.files.len() + input.outside.len() + input.evidence.len() == 0
    {
        return graph;
    }
    let mut b = Builder::new(input, graph);
    super::status::input_status(&mut b.graph, input);
    b.nodes_and_names();
    b.link_imports();
    b.link_uses();
    b.finish_split();
    b.publish_edges();
    b.site_targets();
    super::measures::measure(&mut b.graph);
    b.graph.cycles = super::cycles::describe(&b.graph);
    b.observed();
    b.graph.reasons.sort();
    b.graph.reasons.dedup();
    super::status::sort_diagnostics(&mut b.graph.diagnostics);
    b.graph
}

/// Files whose uses and bindings affect the graph: files in a shared package
/// and files importing a package wildcard into a shared package.
pub fn name_readers(input: &Input) -> Vec<String> {
    if !input.kotlin.is_empty() {
        return vec![];
    }
    let b = Builder::new(input, Graph::default());
    b.files
        .iter()
        .filter(|f| {
            b.names[&f.parsed.package].owners.len() > 1
                || f.parsed.imports.iter().any(|imp| {
                    b.lookup(&imp.path, f.source.layer == Layer::Test).is_some_and(|name| {
                        b.names[name].owners.len() > 1 && imp.path == format!("{name}.*")
                    })
                })
        })
        .map(|f| f.source.path.clone())
        .collect()
}

pub(super) struct Part {
    pub id: String,
    pub module: String,
    pub name: String,
    pub node: Option<usize>,
    pub outside: bool,
}

#[derive(Default)]
pub(super) struct NameIndex {
    pub known: bool,
    pub owners: Vec<usize>,
    pub stems: HashSet<String>,
    pub dirs: HashSet<String>,
    pub all_modules: Vec<String>,
    pub visible: HashMap<String, Vec<usize>>,
    pub unread: HashMap<String, Vec<usize>>,
    pub test_declared: HashMap<String, HashSet<String>>,
    pub test_stems: HashSet<(String, String)>,
}

type EdgeKey = (usize, usize, Layer);
type OutsideKey = (usize, String, String, Layer);
type ExternalKey = (usize, String, Layer);

pub(super) struct Builder<'a> {
    pub input: &'a Input,
    pub graph: Graph,
    pub files: Vec<&'a File>,
    pub file_parts: Vec<usize>,
    pub parts: Vec<Part>,
    part_ids: HashMap<(String, String), usize>,
    pub nodes: Vec<usize>,
    pub names: HashMap<String, NameIndex>,
    pub evidence_by_stem: HashMap<&'a str, Vec<&'a EvidenceFile>>,
    pub production_evidence: Vec<&'a EvidenceFile>,
    pub edges: HashMap<EdgeKey, Edge>,
    outside_edges: HashMap<OutsideKey, OutsideEdge>,
    externals: HashMap<ExternalKey, External>,
    pub split: SplitState,
}

impl<'a> Builder<'a> {
    fn new(input: &'a Input, graph: Graph) -> Self {
        let mut b = Self {
            input,
            graph,
            files: vec![],
            file_parts: vec![],
            parts: vec![],
            part_ids: HashMap::new(),
            nodes: vec![],
            names: HashMap::new(),
            evidence_by_stem: HashMap::new(),
            production_evidence: vec![],
            edges: HashMap::new(),
            outside_edges: HashMap::new(),
            externals: HashMap::new(),
            split: SplitState::default(),
        };
        b.index();
        b
    }

    fn part(&mut self, module: &str, name: &str) -> usize {
        let key = (module.to_owned(), name.to_owned());
        if let Some(&id) = self.part_ids.get(&key) {
            return id;
        }
        let id = self.parts.len();
        self.parts.push(Part {
            id: node_id(module, name),
            module: module.into(),
            name: name.into(),
            node: None,
            outside: false,
        });
        self.part_ids.insert(key, id);
        id
    }

    fn index(&mut self) {
        let mut files: Vec<_> = self.input.files.iter().collect();
        files.sort_by_key(|f| &f.source.path);
        for f in files {
            if f.parsed.package.is_empty() && f.parsed.no_declarations {
                self.graph.non_package_files.push(f.source.path.clone());
                continue;
            }
            let part = self.part(&f.source.module, &f.parsed.package);
            self.files.push(f);
            self.file_parts.push(part);
        }
        for (f, &id) in self.files.iter().zip(&self.file_parts) {
            if f.source.layer == Layer::Test || self.parts[id].node.is_some() {
                continue;
            }
            self.parts[id].node = Some(self.nodes.len());
            self.nodes.push(id);
            let n = self.names.entry(f.parsed.package.clone()).or_default();
            n.known = true;
            n.owners.push(id);
        }
        self.nodes.sort_by_key(|&id| &self.parts[id].id);
        for (node, &id) in self.nodes.iter().enumerate() {
            self.parts[id].node = Some(node);
        }
        let mut outside: Vec<_> = self.input.outside.iter().collect();
        outside.sort_by_key(|o| &o.source.path);
        let mut outside_parts = vec![];
        for o in &outside {
            let id = self.part(&o.source.module, &o.package);
            outside_parts.push(id);
            if o.source.layer == Layer::Test
                || self.parts[id].node.is_some()
                || (o.package.is_empty() && o.parsed && o.no_declarations)
            {
                continue;
            }
            if !self.parts[id].outside {
                self.parts[id].outside = true;
                let n = self.names.entry(o.package.clone()).or_default();
                n.known = true;
                n.owners.push(id);
            }
        }
        for (f, &id) in self.files.iter().zip(&self.file_parts) {
            let n = self.names.entry(f.parsed.package.clone()).or_default();
            n.add_source(&f.source, id, f.parsed.top_level_types.iter().map(String::as_str));
        }
        for (o, id) in outside.into_iter().zip(outside_parts) {
            let n = self.names.entry(o.package.clone()).or_default();
            let declared = if o.parsed {
                o.top_level_types.iter().map(String::as_str).collect()
            } else {
                vec![stem(&o.source.name)]
            };
            n.add_source(&o.source, id, declared.into_iter());
        }
        for e in &self.input.evidence {
            if e.source.layer == Layer::Test {
                continue;
            }
            self.evidence_by_stem.entry(stem(&e.source.name)).or_default().push(e);
            self.production_evidence.push(e);
        }
        // Index possible unread declarations only for shared package names.
        let shared: Vec<_> = self
            .names
            .iter()
            .filter(|(_, n)| n.owners.len() > 1)
            .map(|(name, _)| name.clone())
            .collect();
        for name in shared {
            for e in self.production_evidence.clone() {
                if self.in_package(e, &e.header_package, &name) {
                    let id = self.part(&e.source.module, &name);
                    append_part(
                        self.names
                            .get_mut(&name)
                            .unwrap()
                            .unread
                            .entry(stem(&e.source.name).into())
                            .or_default(),
                        id,
                    );
                }
            }
        }
        for n in self.names.values_mut() {
            n.all_modules.sort();
            n.all_modules.dedup();
        }
    }

    fn nodes_and_names(&mut self) {
        self.graph.packages = self
            .nodes
            .iter()
            .map(|&id| {
                let p = &self.parts[id];
                Package {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    module: p.module.clone(),
                    ..Package::default()
                }
            })
            .collect();
        let mut tests: BTreeMap<String, TestSource> = BTreeMap::new();
        for (f, &id) in self.files.iter().zip(&self.file_parts) {
            let p = &self.parts[id];
            if f.source.layer == Layer::Production {
                let package = &mut self.graph.packages[p.node.unwrap()];
                package.files.push(f.source.path.clone());
                package.code_lines += f.parsed.code_lines;
            } else if p.node.is_none() {
                tests
                    .entry(p.id.clone())
                    .or_insert_with(|| TestSource {
                        id: p.id.clone(),
                        name: p.name.clone(),
                        module: p.module.clone(),
                        files: vec![],
                    })
                    .files
                    .push(f.source.path.clone());
            }
        }
        self.graph.test_sources = tests.into_values().collect();
        if self.names.values().any(|n| n.owners.len() > 1) {
            self.graph.split_imports = Some(SplitCounts::default());
        }
    }

    // One map lookup per dot, longest prefix first. Empty names cannot be targets.
    pub fn lookup<'p>(&self, path: &'p str, test: bool) -> Option<&'p str> {
        path.match_indices('.').rev().map(|(i, _)| &path[..i]).find(|name| {
            !name.is_empty()
                && self.names.get(*name).is_some_and(|n| n.known && (test || !n.owners.is_empty()))
        })
    }

    fn link_imports(&mut self) {
        for i in 0..self.files.len() {
            let f = self.files[i];
            let from = self.file_parts[i];
            let scope = NameScope::new(f);
            for imp in &f.parsed.imports {
                let site = Site {
                    path: f.source.path.clone(),
                    import_path: imp.path.clone(),
                    star: imp.star,
                    r#static: imp.r#static,
                    kind: SiteKind::Import,
                    position: imp.position.clone(),
                    target: Target::default(),
                };
                let Some(name) = self.lookup(&imp.path, f.source.layer == Layer::Test) else {
                    self.external(from, f.source.layer, site);
                    continue;
                };
                let n = &self.names[name];
                if f.source.layer == Layer::Test
                    && n.owners.len() < 2
                    && n.test_stems
                        .contains(&(f.source.module.clone(), first_name(name, &imp.path).into()))
                {
                    continue;
                }
                match n.owners.len() {
                    0 => {}
                    1 => {
                        let target = n.owners[0];
                        if target != from && !self.has_evidence(name, imp) {
                            self.external(from, f.source.layer, site);
                        } else {
                            self.link(f.source.layer, from, target, site);
                        }
                    }
                    _ => {
                        let targets = self.imported(f, &scope, from, name, imp, &site);
                        for target in targets {
                            self.link(f.source.layer, from, target, site.clone());
                        }
                    }
                }
            }
        }
    }

    fn link_uses(&mut self) {
        for i in 0..self.files.len() {
            let f = self.files[i];
            if self.names[&f.parsed.package].owners.len() > 1 {
                self.same_package_uses(f, self.file_parts[i]);
            }
        }
    }

    pub fn link(&mut self, layer: Layer, from: usize, target: usize, site: Site) {
        if target == from {
            return;
        }
        let to = &self.parts[target];
        if to.outside {
            let edge = OutsideEdge {
                from: self.parts[from].id.clone(),
                to: to.id.clone(),
                class: CLASS_REPOSITORY_MODULE.into(),
                to_module: to.module.clone(),
                to_package: to.name.clone(),
                layer,
                ..OutsideEdge::default()
            };
            self.outside_edge(from, to.id.clone(), edge, site);
            return;
        }
        self.edges
            .entry((from, target, layer))
            .or_insert_with(|| Edge {
                from: self.parts[from].id.clone(),
                to: to.id.clone(),
                layer,
                sites: vec![],
            })
            .sites
            .push(site);
    }

    pub fn outside_edge(&mut self, from: usize, target: String, edge: OutsideEdge, site: Site) {
        self.outside_edges
            .entry((from, target, edge.class.clone(), edge.layer))
            .or_insert(edge)
            .sites
            .push(site);
    }

    fn external(&mut self, from: usize, layer: Layer, site: Site) {
        self.externals
            .entry((from, site.import_path.clone(), layer))
            .or_insert_with(|| {
                let class = if site.import_path.starts_with("java.")
                    || site.import_path.starts_with("kotlin.")
                {
                    CLASS_STANDARD
                } else {
                    CLASS_EXTERNAL
                };
                External {
                    from: self.parts[from].id.clone(),
                    import_path: site.import_path.clone(),
                    class: class.into(),
                    layer,
                    sites: vec![],
                }
            })
            .sites
            .push(site);
    }

    fn publish_edges(&mut self) {
        self.graph.edges = self.edges.values().cloned().collect();
        self.graph.edges.sort_by(|a, b| (&a.from, &a.to, a.layer).cmp(&(&b.from, &b.to, b.layer)));
        if !self.outside_edges.is_empty() || self.graph.outside_scope_edges.is_some() {
            let mut outside: Vec<_> = self.outside_edges.drain().map(|(_, e)| e).collect();
            outside.sort_by(|a, b| {
                (&a.from, &a.to, a.layer, &a.to_package, &a.class).cmp(&(
                    &b.from,
                    &b.to,
                    b.layer,
                    &b.to_package,
                    &b.class,
                ))
            });
            self.graph.outside_scope_edges = Some(outside);
        }
        self.graph.external = self.externals.drain().map(|(_, e)| e).collect();
        self.graph.external.sort_by(|a, b| {
            (&a.from, &a.import_path, a.layer).cmp(&(&b.from, &b.import_path, b.layer))
        });
    }

    fn observed(&mut self) {
        let g = &mut self.graph;
        g.observed = Observed {
            packages: g.packages.len(),
            modules: g.packages.iter().map(|p| &p.module).collect::<HashSet<_>>().len(),
            code_lines: g.packages.iter().map(|p| p.code_lines).sum(),
            production_edges: g.edges.iter().filter(|e| e.layer == Layer::Production).count(),
            test_edges: g.edges.iter().filter(|e| e.layer == Layer::Test).count(),
        };
    }
}

impl NameIndex {
    fn add_source<'a>(
        &mut self,
        source: &crate::facts::Source,
        part: usize,
        declares: impl Iterator<Item = &'a str>,
    ) {
        if source.layer == Layer::Test {
            self.known = true;
            self.test_stems.insert((source.module.clone(), stem(&source.name).into()));
            for name in declares {
                self.test_declared.entry(name.into()).or_default().insert(source.module.clone());
            }
        } else {
            self.stems.insert(stem(&source.name).into());
            self.dirs.insert(source.dir.clone());
            self.all_modules.push(source.module.clone());
            for name in declares {
                append_part(self.visible.entry(name.into()).or_default(), part);
            }
        }
    }
}

pub(super) fn stem(name: &str) -> &str {
    name.strip_suffix(".java").unwrap_or(name)
}
pub(super) fn first_name<'a>(package: &str, path: &'a str) -> &'a str {
    let rest = path.strip_prefix(package).and_then(|s| s.strip_prefix('.')).unwrap_or(path);
    rest.split('.').next().unwrap_or("")
}
pub(super) fn append_part(parts: &mut Vec<usize>, part: usize) {
    if !parts.contains(&part) {
        parts.push(part);
    }
}

impl Builder<'_> {
    pub fn in_package(&self, e: &EvidenceFile, known: &str, name: &str) -> bool {
        if e.source.layer == Layer::Test {
            return false;
        }
        if !known.is_empty() {
            return known == name;
        }
        if !name.is_empty() {
            let path = name.replace('.', "/");
            if e.source.dir == path || e.source.dir.ends_with(&format!("/{path}")) {
                return true;
            }
        }
        self.names.get(name).is_some_and(|n| n.dirs.contains(&e.source.dir))
    }

    fn has_evidence(&self, name: &str, imp: &Import) -> bool {
        if imp.path == format!("{name}.*") {
            return true;
        }
        let rest = &imp.path[name.len() + 1..];
        if !rest.contains('.') && !imp.r#static && !imp.star {
            return true;
        }
        let first = first_name(name, &imp.path);
        self.names[name].stems.contains(first)
            || self
                .evidence_by_stem
                .get(first)
                .is_some_and(|files| files.iter().any(|e| self.in_package(e, "", name)))
    }
}
