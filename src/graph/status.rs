use super::model::*;
use crate::facts::{Cause, Layer};

pub(super) fn sort_diagnostics(diagnostics: &mut [Diagnostic]) {
    diagnostics.sort_by(|a, b| {
        (&a.code, &a.path, a.package.as_deref().unwrap_or("")).cmp(&(
            &b.code,
            &b.path,
            b.package.as_deref().unwrap_or(""),
        ))
    });
}

pub(super) fn kotlin_stops(g: &mut Graph, input: &Input) -> bool {
    if input.kotlin.is_empty() {
        return false;
    }
    g.status = Status::Unavailable;
    g.reasons.push(REASON_KOTLIN.into());
    g.diagnostics = input
        .kotlin
        .iter()
        .map(|path| Diagnostic {
            code: CODE_KOTLIN_SOURCE.into(),
            path: path.clone(),
            package: None,
        })
        .collect();
    sort_diagnostics(&mut g.diagnostics);
    true
}

pub(super) fn input_status(g: &mut Graph, input: &Input) {
    let mut partial = input.selection_incomplete || input.boundary_unknown;
    let mut add = |code: &str, path: &str| {
        partial = true;
        g.diagnostics.push(Diagnostic { code: code.into(), path: path.into(), package: None });
    };
    if input.boundary_unknown {
        add(CODE_MODULE_BOUNDARY_UNKNOWN, "");
    }
    let mut outside_incomplete = !g.scope.is_empty() && input.selection_incomplete;
    for e in &input.evidence {
        if e.cause == Cause::Excluded {
            continue;
        }
        if !e.outside {
            if e.source.layer != Layer::Test {
                add(CODE_SOURCE_UNAVAILABLE, &e.source.path);
            }
        } else if e.cause == Cause::Unparsed {
            add(CODE_PACKAGE_HEADER_UNCLEAR, &e.source.path);
        } else {
            outside_incomplete = true;
            add(CODE_OUTSIDE_SCOPE_SOURCE_UNAVAILABLE, &e.source.path);
        }
    }
    if outside_incomplete {
        add(CODE_OUTSIDE_SCOPE_INCOMPLETE, "");
    }
    if partial {
        g.status = Status::Partial;
        g.reasons.push(REASON_PARTIAL.into());
    }
}

impl Graph {
    /// Whether every diagnostic, except a shared package, names a failed source.
    pub fn only_source_unavailable(&self) -> bool {
        self.source_only().0
    }

    fn source_only(&self) -> (bool, bool) {
        let (mut only, mut found) = (true, false);
        for d in &self.diagnostics {
            match d.code.as_str() {
                CODE_SPLIT_PACKAGE => {}
                CODE_SOURCE_UNAVAILABLE => found = true,
                _ => only = false,
            }
        }
        (only, found)
    }

    /// Whether CE, CA and transitive importers may be published. The caller
    /// decides whether failed files satisfy the omission rule.
    pub fn measures_stand(&self, omitted: bool) -> bool {
        match self.status {
            Status::Complete => return true,
            Status::Unavailable => return false,
            Status::Partial => {}
        }
        self.reasons.iter().all(|reason| match reason.as_str() {
            REASON_SPLIT_PACKAGE_RESOLVED => true,
            REASON_SPLIT_PACKAGE => self.split_packages.as_ref().is_some_and(|s| s.limit.within),
            REASON_PARTIAL => omitted && self.source_only() == (true, true),
            _ => false,
        })
    }
}
