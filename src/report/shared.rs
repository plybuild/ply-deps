use super::{Display, Writer};
use crate::{explain, graph, reach};
use std::ops::{Deref, DerefMut};
pub(super) const GRAPH_PROFILE: &str = "jvm-package-imports/v1";
pub(super) const GRAMMAR: &str = "tree-sitter-java/v0.23.5";

#[derive(Default)]
pub(super) struct Doc(pub Writer);
impl Deref for Doc {
    type Target = Writer;
    fn deref(&self) -> &Writer {
        &self.0
    }
}
impl DerefMut for Doc {
    fn deref_mut(&mut self) -> &mut Writer {
        &mut self.0
    }
}
impl Doc {
    pub fn text(&mut self, name: &str, value: &str) {
        self.field(name);
        self.string(value);
    }
    pub fn optional(&mut self, name: &str, value: &str) {
        self.field(name);
        if value.is_empty() {
            self.null();
        } else {
            self.string(value);
        }
    }
    pub fn number(&mut self, name: &str, value: usize) {
        self.field(name);
        self.int(value as u64);
    }
    pub fn flag(&mut self, name: &str, value: bool) {
        self.field(name);
        self.bool(value);
    }
    pub fn nil(&mut self, name: &str) {
        self.field(name);
        self.null();
    }
    pub fn object(&mut self, name: &str, body: impl FnOnce(&mut Self)) {
        self.field(name);
        self.begin_object();
        body(self);
        self.end_object();
    }
    pub fn fraction(&mut self, name: &str, value: Option<reach::Ratio>, display: Display) {
        self.field(name);
        if let Some(value) = value {
            self.ratio(value, display);
        } else {
            self.null();
        }
    }
    pub fn texts<S: AsRef<str>>(&mut self, name: &str, items: &[S]) {
        self.plain(name, items, |d, s| d.string(s.as_ref()));
    }
    pub fn plain<T>(&mut self, name: &str, items: &[T], each: impl Fn(&mut Self, &T)) {
        self.field(name);
        self.elements(items, each);
    }
    pub fn elements<T>(&mut self, items: &[T], each: impl Fn(&mut Self, &T)) {
        self.begin_list();
        for item in items {
            each(self, item);
        }
        self.end_list();
    }
    pub fn top<T>(&mut self, name: &str, all: &[T], limit: usize, each: impl Fn(&mut Self, &T)) {
        let list = explain::truncate(all, limit);
        self.object(name, |d| {
            d.plain("items", list.items, each);
            d.number("total", list.total);
            d.flag("truncated", list.truncated);
        });
    }
    pub fn scope(&mut self, g: &graph::Graph) {
        self.object("scope", |d| {
            d.text("kind", if g.scope.is_empty() { "repository" } else { "module" });
            d.texts("paths", &g.scope);
        });
    }
    pub fn observed(&mut self, o: &graph::Observed) {
        self.object("observed", |d| {
            d.number("packages", o.packages);
            d.number("modules", o.modules);
            d.number("production_edges", o.production_edges);
            d.number("test_edges", o.test_edges);
            d.number("code_lines", o.code_lines);
        });
    }
    pub fn layers(&mut self, name: &str, l: &graph::Layers) {
        self.object(name, |d| {
            d.number("production", l.production);
            d.number("test", l.test);
        });
    }
    pub fn split_counts(&mut self, name: &str, c: &graph::SplitCounts) {
        self.object(name, |d| {
            d.layers("resolved", &c.resolved);
            d.layers("unresolved", &c.unresolved);
        });
    }
    pub fn split_imports(&mut self, g: &graph::Graph) {
        if let Some(c) = &g.split_imports {
            self.split_counts("split_imports", c);
        } else {
            self.nil("split_imports");
        }
    }
    pub fn unresolved_reasons(&mut self, name: &str, r: &graph::UnresolvedReasons) {
        self.object(name, |d| {
            d.number("ambiguous_declaration", r.ambiguous_declaration);
            d.number("binding_uncertain", r.binding_uncertain);
            d.number("competing_star_import", r.competing_star_import);
            d.number("declaration_not_found", r.declaration_not_found);
            d.number("internal_declaration", r.internal_declaration);
            d.number("star_import", r.star_import);
            d.number("target_source_unavailable", r.target_source_unavailable);
        });
    }
    pub fn split_packages(&mut self, g: &graph::Graph, limit: Option<usize>) {
        let Some(s) = &g.split_packages else {
            self.nil("split_packages");
            return;
        };
        self.object("split_packages", |d| {
            d.number("names", s.names);
            d.split_counts("uses", &s.uses);
            d.layers("use_edges", &s.use_edges);
            d.object("limit", |d| {
                d.number("unresolved_sites", s.limit.unresolved_sites);
                d.number("of_sites", s.limit.of_sites);
                d.number("allowed_sites", s.limit.allowed_sites);
                d.flag("within", s.limit.within);
            });
            d.unresolved_reasons("unresolved_reasons", &s.unresolved_reasons);
            d.texts("not_measured", &s.not_measured);
            if let Some(limit) = limit {
                d.top("unresolved", &s.unresolved, limit, |d, r| d.unresolved_row(r, true));
            } else {
                d.plain("unresolved", &s.unresolved, |d, r| d.unresolved_row(r, false));
            }
        });
    }
    fn unresolved_row(&mut self, r: &graph::UnresolvedRow, limited: bool) {
        self.begin_object();
        self.text("from", &r.from);
        self.text("layer", r.layer.as_str());
        self.text("kind", r.kind.as_str());
        self.text("package", &r.package);
        self.text("name", &r.name);
        self.text("reason", r.reason.as_str());
        self.texts("candidate_modules", &r.candidate_modules);
        if limited {
            self.top("sites", &r.sites, explain::UNRESOLVED_SITE_LIMIT, Self::split_site);
        } else {
            self.plain("sites", &r.sites, Self::split_site);
        }
        self.end_object();
    }
    fn split_site(&mut self, s: &graph::SplitSite) {
        self.begin_object();
        self.text("path", &s.path);
        self.number("line", s.line);
        self.number("column", s.column);
        self.end_object();
    }
    pub fn diagnostic(&mut self, x: &graph::Diagnostic) {
        self.begin_object();
        self.text("code", &x.code);
        self.optional("path", &x.path);
        self.field("package");
        if let Some(package) = &x.package {
            self.string(package);
        } else {
            self.null();
        }
        self.end_object();
    }
}
