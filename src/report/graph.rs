use super::{
    NotCanonical,
    shared::{Doc, GRAMMAR, GRAPH_PROFILE},
};
use crate::graph;

pub struct Graph<'a> {
    pub graph: &'a graph::Graph,
    pub measures_stand: bool,
}
impl Graph<'_> {
    pub fn bytes(&self) -> Result<Vec<u8>, NotCanonical> {
        let mut d = Doc::default();
        let g = self.graph;
        d.begin_object();
        d.text("schema", "ply-deps-graph/v1");
        d.text("profile", GRAPH_PROFILE);
        d.text("grammar", GRAMMAR);
        d.scope(g);
        d.text("status", g.status.as_str());
        d.texts("reasons", &g.reasons);
        d.observed(&g.observed);
        d.plain("packages", &g.packages, |d, p| {
            d.begin_object();
            d.text("id", &p.id);
            d.text("package", &p.name);
            d.text("module", &p.module);
            d.texts("files", &p.files);
            d.number("code_lines", p.code_lines);
            for (name, value) in
                [("ce", p.ce), ("ca", p.ca), ("transitive_importers", p.transitive_importers)]
            {
                if self.measures_stand {
                    d.number(name, value);
                } else {
                    d.nil(name);
                }
            }
            d.end_object();
        });
        d.plain("edges", &g.edges, |d, e| {
            d.begin_object();
            d.text("from", &e.from);
            d.text("to", &e.to);
            d.text("layer", e.layer.as_str());
            d.sites(&e.sites, true);
            d.end_object();
        });
        if let Some(edges) = &g.outside_scope_edges {
            d.plain("outside_scope_edges", edges, Doc::outside_edge);
        } else {
            d.nil("outside_scope_edges");
        }
        d.plain("external", &g.external, |d, e| {
            d.begin_object();
            d.text("from", &e.from);
            d.text("import_path", &e.import_path);
            d.text("class", &e.class);
            d.text("layer", e.layer.as_str());
            d.sites(&e.sites, false);
            d.end_object();
        });
        d.plain("cyclic_components", &g.cyclic_components, |d, c| {
            d.elements(c, |d, s| d.string(s))
        });
        d.plain("test_sources", &g.test_sources, |d, t| {
            d.begin_object();
            d.text("id", &t.id);
            d.text("package", &t.name);
            d.text("module", &t.module);
            d.texts("files", &t.files);
            d.end_object();
        });
        d.texts("non_package_files", &g.non_package_files);
        d.split_imports(g);
        d.split_packages(g, None);
        d.object("site_targets", |d| {
            let t = &g.site_targets;
            d.layers("sites", &t.sites);
            d.layers("resolved", &t.resolved);
            d.layers("unresolved", &t.unresolved);
            d.object("reasons", |d| {
                d.number("ambiguous_declaration", t.reasons.ambiguous_declaration);
                d.number("declaration_not_found", t.reasons.declaration_not_found);
                d.number("star_import", t.reasons.star_import);
                d.number("target_source_unavailable", t.reasons.target_source_unavailable);
            });
        });
        d.plain("diagnostics", &g.diagnostics, Doc::diagnostic);
        d.end_object();
        d.0.finish()
    }
}
impl Doc {
    fn outside_edge(&mut self, e: &graph::OutsideEdge) {
        self.begin_object();
        self.text("from", &e.from);
        self.optional("to", &e.to);
        self.text("class", &e.class);
        self.optional("to_module", &e.to_module);
        if e.class == graph::CLASS_SPLIT_PACKAGE_MODULE {
            self.texts("to_module_candidates", &e.to_module_candidates);
        } else {
            self.nil("to_module_candidates");
        }
        self.text("to_package", &e.to_package);
        self.text("layer", e.layer.as_str());
        self.sites(&e.sites, false);
        self.end_object();
    }
    fn sites(&mut self, sites: &[graph::Site], targets: bool) {
        self.plain("sites", sites, |d, s| {
            d.begin_object();
            d.text("path", &s.path);
            d.text("import_path", &s.import_path);
            d.flag("star", s.star);
            d.flag("static", s.r#static);
            d.text("kind", s.kind.as_str());
            d.number("line", s.position.line);
            d.number("column", s.position.column);
            d.number("offset", s.position.offset);
            d.number("end_offset", s.position.end_offset);
            if targets {
                d.object("target", |d| {
                    if s.target.resolved() {
                        d.text("status", "resolved");
                        d.text("path", &s.target.path);
                        d.texts::<&str>("reasons", &[]);
                    } else {
                        d.text("status", "unresolved");
                        d.nil("path");
                        d.texts("reasons", &[s.target.reason.map_or("", |r| r.as_str())]);
                    }
                });
            } else {
                d.nil("target");
            }
            d.end_object();
        });
    }
}
