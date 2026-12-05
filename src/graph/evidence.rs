use super::{
    binding::NameScope,
    build::Builder,
    model::{Reason, ReferenceKind},
};
use crate::facts::{File, Layer, NameUse};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Local {
    #[default]
    None,
    Certain,
    Uncertain,
}

#[derive(Default)]
pub(super) struct Evidence {
    pub visible: Vec<usize>,
    pub unknown: Vec<usize>,
    pub helper: bool,
    pub local: Local,
    pub competing: bool,
}

impl Evidence {
    fn known(&self) -> bool {
        !self.visible.is_empty() || self.helper
    }

    pub fn outcome(&self, from: usize, kind: ReferenceKind) -> (Option<usize>, Option<Reason>) {
        let own = if kind == ReferenceKind::Import { None } else { Some(from) };
        if kind != ReferenceKind::Import && (!self.known() || self.local == Local::Certain) {
            return (None, None);
        }
        if !other_than(&self.visible, own)
            && !other_than(&self.unknown, own)
            && (self.helper || own.is_some_and(|id| self.visible.contains(&id)))
        {
            return (None, None);
        }
        if self.local == Local::Uncertain {
            return (None, Some(Reason::BindingUncertain));
        }
        if self.competing && kind == ReferenceKind::StarImport {
            return (None, Some(Reason::CompetingStarImport));
        }
        self.decide()
    }

    fn decide(&self) -> (Option<usize>, Option<Reason>) {
        let reason = match self.visible.as_slice() {
            [] if !self.unknown.is_empty() => Reason::TargetSourceUnavailable,
            [] => Reason::DeclarationNotFound,
            [target] => {
                if other_than(&self.unknown, Some(*target)) {
                    Reason::TargetSourceUnavailable
                } else if self.helper {
                    Reason::AmbiguousDeclaration
                } else {
                    return (Some(*target), None);
                }
            }
            _ => Reason::AmbiguousDeclaration,
        };
        (None, Some(reason))
    }

    pub fn possible<'a>(&'a self, owners: &'a [usize]) -> &'a [usize] {
        if !self.unknown.is_empty() || self.helper || self.visible.is_empty() {
            owners
        } else {
            &self.visible
        }
    }
}

fn other_than(parts: &[usize], own: Option<usize>) -> bool {
    parts.len() > 1 || parts.first().is_some_and(|&id| Some(id) != own)
}

impl Builder<'_> {
    pub fn evidence(
        &self,
        package: &str,
        f: &File,
        scope: &NameScope<'_>,
        name: &str,
        usage: Option<&NameUse>,
    ) -> Evidence {
        let index = self.names.get(package);
        let mut e = Evidence {
            helper: self.helper(f, package, name),
            visible: index.and_then(|n| n.visible.get(name)).cloned().unwrap_or_default(),
            ..Evidence::default()
        };
        if usage.is_some() && !e.known() {
            return e;
        }
        e.unknown = index.and_then(|n| n.unread.get(name)).cloned().unwrap_or_default();
        let Some(usage) = usage else {
            return e;
        };
        let (bound, uncertain) = scope.binding_at(usage);
        if scope.imported.contains(name) || bound || self.declared_locally(package, f, name) {
            e.local = Local::Certain;
            return e;
        }
        if uncertain || scope.uncertain_imports.contains(name) {
            e.local = Local::Uncertain;
        }
        e.competing = self.competing_star(package, f, name);
        e
    }

    fn helper(&self, f: &File, package: &str, name: &str) -> bool {
        f.source.layer == Layer::Test
            && self
                .names
                .get(package)
                .and_then(|n| n.test_declared.get(name))
                .is_some_and(|modules| modules.contains(&f.source.module))
    }

    fn declares(&self, package: &str, name: &str) -> bool {
        self.names
            .get(package)
            .and_then(|n| n.visible.get(name))
            .is_some_and(|parts| !parts.is_empty())
    }

    fn declared_locally(&self, package: &str, f: &File, name: &str) -> bool {
        if f.parsed.package != package {
            self.declares(&f.parsed.package, name) || self.helper(f, &f.parsed.package, name)
        } else {
            f.parsed.top_level_types.iter().any(|n| n == name)
        }
    }

    fn competing_star(&self, package: &str, f: &File, name: &str) -> bool {
        f.parsed.imports.iter().any(|imp| {
            let Some(other) = imp.path.strip_suffix(".*") else {
                return false;
            };
            imp.star
                && !imp.r#static
                && other != package
                && (self.declares(other, name) || self.helper(f, other, name))
        })
    }
}
