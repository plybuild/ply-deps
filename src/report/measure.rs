use super::{
    Display::{Percent, Points, Score},
    NotCanonical,
    shared::{Doc, GRAMMAR, GRAPH_PROFILE},
};
use crate::{explain, graph, reach};

#[derive(Clone, Debug, Default)]
pub struct Files {
    pub production: usize,
    pub test: usize,
    pub excluded: Excluded,
    pub unmeasured: Vec<Unmeasured>,
    pub unreadable_directories: Vec<String>,
}
#[derive(Clone, Debug, Default)]
pub struct Excluded {
    pub generated_file: usize,
    pub ignored_name: usize,
    pub symlink: usize,
}
#[derive(Clone, Debug)]
pub struct Unmeasured {
    pub path: String,
    pub category: String,
    pub reason: String,
}

pub struct Measure<'a> {
    pub graph: &'a graph::Graph,
    pub files: &'a Files,
    pub dependencies: &'a reach::Measurement,
    pub explanation: &'a explain::Explanation,
    pub limit: usize,
}
impl Measure<'_> {
    pub fn bytes(&self) -> Result<Vec<u8>, NotCanonical> {
        let mut d = Doc::default();
        d.begin_object();
        d.text("schema", "ply-deps/v1");
        d.model();
        d.scope(self.graph);
        self.files(&mut d);
        self.graph(&mut d);
        self.dependencies(&mut d);
        d.top("packages", &self.explanation.rows, self.limit, Doc::package_row);
        self.cycles(&mut d);
        d.end_object();
        d.0.finish()
    }
    fn files(&self, d: &mut Doc) {
        let f = self.files;
        d.object("files", |d| {
            d.number("production", f.production);
            d.number("test", f.test);
            d.object("excluded", |d| {
                d.number("generated_file", f.excluded.generated_file);
                d.number("ignored_name", f.excluded.ignored_name);
                d.number("symlink", f.excluded.symlink);
            });
            d.top("unmeasured", &f.unmeasured, self.limit, |d, u| {
                d.begin_object();
                d.text("path", &u.path);
                d.text("category", &u.category);
                d.text("reason", &u.reason);
                d.end_object();
            });
            d.top("unreadable_directories", &f.unreadable_directories, self.limit, |d, s| {
                d.string(s)
            });
        });
    }
    fn graph(&self, d: &mut Doc) {
        let g = self.graph;
        d.object("graph", |d| {
            d.text("status", g.status.as_str());
            d.texts("reasons", &g.reasons);
            d.observed(&g.observed);
            d.top("non_package_files", &g.non_package_files, self.limit, |d, s| d.string(s));
            d.split_imports(g);
            d.split_packages(g, Some(self.limit));
            if let Some(edges) = &g.outside_scope_edges {
                let production = edges.iter().filter(|e| e.layer.as_str() == "production").count();
                d.layers(
                    "outside_scope_edges",
                    &graph::Layers { production, test: edges.len() - production },
                );
            } else {
                d.nil("outside_scope_edges");
            }
            d.top("diagnostics", &g.diagnostics, self.limit, Doc::diagnostic);
        });
    }
    fn dependencies(&self, d: &mut Doc) {
        let (r, x) = (self.dependencies, self.explanation);
        d.object("dependencies", |d| {
            d.text("status", r.status.as_str());
            d.texts("reasons", &r.reasons);
            d.fraction("value", r.value, Score);
            d.field("target_met");
            if let Some(v) = r.target_met {
                d.bool(v);
            } else {
                d.null();
            }
            d.optional("limited_by", x.limited_by.map_or("", |v| v.as_str()));
            d.fraction("R", r.r, Percent);
            d.fraction("own", r.own, Percent);
            d.fraction("importers", r.importers, Percent);
            d.fraction("slope", x.slope, Points);
            if let Some(c) = &r.context {
                d.object("context", |d| {
                    d.text(
                        "universe",
                        if self.graph.scope.is_empty() {
                            "jvm_production"
                        } else {
                            "jvm_module_scope"
                        },
                    );
                    d.number("packages", c.packages);
                    d.number("production_edges", c.production_edges);
                    d.field("T");
                    d.int(c.t);
                });
            } else {
                d.nil("context");
            }
            if let Some(o) = &x.omitted {
                d.object("omitted", |d| {
                    d.number("files", o.files);
                    d.number("of_files", o.of_files);
                });
            } else {
                d.nil("omitted");
            }
            if let Some(u) = &x.unresolved {
                d.object("unresolved", |d| {
                    d.number("sites", u.sites);
                    d.number("of_sites", u.of_sites);
                    d.unresolved_reasons("reasons", &u.reasons);
                });
            } else {
                d.nil("unresolved");
            }
        });
    }
    fn cycles(&self, d: &mut Doc) {
        let c = &self.graph.cycles;
        d.object("cycles", |d| {
            d.top("components", &c.components, self.limit, |d, c| {
                d.begin_object();
                d.text("id", &c.id);
                d.number("size", c.size);
                d.number("lines", c.lines);
                d.top("packages", &c.packages, self.limit, |d, s| d.string(s));
                d.top("mutual_pairs", &c.mutual_pairs, self.limit, |d, p| {
                    d.begin_object();
                    d.text("a", &p.a);
                    d.text("b", &p.b);
                    self.direction(d, "a_to_b", &p.a_to_b);
                    self.direction(d, "b_to_a", &p.b_to_a);
                    d.end_object();
                });
                d.top("top_holders", &c.top_holders, self.limit, |d, h| {
                    d.begin_object();
                    d.text("file", &h.file);
                    d.number("pairs", h.pairs);
                    d.number("sites", h.sites);
                    d.end_object();
                });
                d.end_object();
            });
            d.number("test_edges_in_components", c.test_edges_in_components);
        });
    }
    fn direction(&self, d: &mut Doc, name: &str, dir: &graph::Direction) {
        d.object(name, |d| {
            d.number("sites", dir.sites);
            d.top("holders", &dir.holders, self.limit, |d, h| {
                d.begin_object();
                d.text("from_file", &h.from_file);
                d.optional("to_file", &h.to_file);
                d.top("lines", &h.lines, explain::HOLDER_LINE_LIMIT, |d, n| d.int(*n as u64));
                d.end_object();
            });
        });
    }
}
impl Doc {
    fn model(&mut self) {
        self.object("model", |d| {
            d.text("id", "reach-jvm-v1");
            d.flag("experimental", true);
            d.flag("calibrated", false);
            d.text("weight", "code_lines_minus_generated");
            d.text("edges", "production_resolved");
            d.object("scale", |d| {
                d.text("id", "anchored_b");
                d.plain(
                    "points",
                    &[("1/10", "10/1"), ("1/4", "9/1"), ("1/1", "1/1")],
                    |d, (r, v)| {
                        d.begin_object();
                        d.text("reach", r);
                        d.text("value", v);
                        d.end_object();
                    },
                );
            });
            d.field("minimum_code_lines");
            d.int(reach::MINIMUM_CODE_LINES);
            d.text("target", "9/1");
            d.text("display", "floor_1_decimal");
            d.text("graph_profile", GRAPH_PROFILE);
            d.text("grammar", GRAMMAR);
        });
    }
    fn package_row(&mut self, x: &explain::PackageRow) {
        let r = &x.row;
        self.begin_object();
        self.number("rank", r.rank);
        self.text("id", &r.id);
        self.text("module", &x.module);
        self.text("package", &x.package);
        self.number("files", x.files);
        self.field("weight");
        self.int(r.weight);
        for (name, value) in [
            ("share", r.share),
            ("reach", r.reach),
            ("cost", r.cost),
            ("contribution", r.contribution),
            ("cumulative_cost", r.cumulative_cost),
            ("own_term", r.own_term),
            ("importers_term", r.importers_term),
        ] {
            self.fraction(name, Some(value), Percent);
        }
        self.fraction("own_points", x.own_points, Points);
        self.fraction("importers_points", x.importers_points, Points);
        self.number("ce", x.ce);
        self.number("ca", x.ca);
        self.number("transitive_importers", r.transitive_importers);
        self.field("importer_weight");
        self.int(r.importer_weight);
        self.end_object();
    }
}
