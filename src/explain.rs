//! What limits the value and the points attributable to each ranked package.
use crate::{graph, reach};
use std::{cmp::Ordering, collections::HashMap};

pub const HOLDER_LINE_LIMIT: usize = 20;
pub const UNRESOLVED_SITE_LIMIT: usize = 20;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LimitedBy {
    Own,
    Importers,
    Both,
    None,
}
impl LimitedBy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Own => "own",
            Self::Importers => "importers",
            Self::Both => "both",
            Self::None => "none",
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Explanation {
    pub limited_by: Option<LimitedBy>,
    pub slope: Option<reach::Ratio>,
    pub rows: Vec<PackageRow>,
    pub omitted: Option<reach::Omitted>,
    pub unresolved: Option<Unresolved>,
}
#[derive(Clone, Debug)]
pub struct Unresolved {
    pub sites: usize,
    pub of_sites: usize,
    pub reasons: graph::UnresolvedReasons,
}
#[derive(Clone, Debug)]
pub struct PackageRow {
    pub row: reach::Row,
    pub module: String,
    pub package: String,
    pub files: usize,
    pub ce: usize,
    pub ca: usize,
    pub own_points: Option<reach::Ratio>,
    pub importers_points: Option<reach::Ratio>,
}

/// Enrich the complete ranked rows, without recalculating or sorting them.
pub fn explain(
    g: &graph::Graph,
    result: &reach::Measurement,
    omitted: Option<reach::Omitted>,
) -> Result<Explanation, reach::Error> {
    let mut out = Explanation::default();
    if result.context.is_some() {
        out.omitted = omitted;
        if let Some(s) = &g.split_packages
            && s.limit.unresolved_sites > 0
        {
            out.unresolved = Some(Unresolved {
                sites: s.limit.unresolved_sites,
                of_sites: s.limit.of_sites,
                reasons: s.unresolved_reasons.clone(),
            });
        }
    }
    if result.status == reach::Status::Measured
        && let (Some(r), Some(own), Some(importers)) = (result.r, result.own, result.importers)
    {
        let slope = reach::slope(r);
        out.slope = Some(slope);
        out.limited_by = Some(if slope == reach::Ratio::default() {
            LimitedBy::None
        } else {
            match own.cmp(&importers) {
                Ordering::Greater => LimitedBy::Own,
                Ordering::Less => LimitedBy::Importers,
                Ordering::Equal => LimitedBy::Both,
            }
        });
    }
    let packages: HashMap<_, _> = g.packages.iter().map(|p| (&p.id, p)).collect();
    for row in &result.rows {
        let p = packages.get(&row.id).ok_or_else(|| {
            reach::Error::Invariant(format!("the ranked package {} is not in the graph", row.id))
        })?;
        out.rows.push(PackageRow {
            row: row.clone(),
            module: p.module.clone(),
            package: p.name.clone(),
            files: p.files.len(),
            ce: p.ce,
            ca: p.ca,
            own_points: out.slope.map(|s| row.own_term * s),
            importers_points: out.slope.map(|s| row.importers_term * s),
        });
    }
    Ok(out)
}

pub struct List<'a, T> {
    pub items: &'a [T],
    pub total: usize,
    pub truncated: bool,
}
pub fn truncate<T>(all: &[T], limit: usize) -> List<'_, T> {
    List { items: &all[..all.len().min(limit)], total: all.len(), truncated: all.len() > limit }
}

#[cfg(test)]
mod tests;
