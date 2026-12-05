use crate::facts::{EvidenceFile, File, Layer, OutsideFile, Position};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "snake_case"))]
pub enum Status {
    #[default]
    Complete,
    Partial,
    Unavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "snake_case"))]
pub enum Reason {
    AmbiguousDeclaration,
    BindingUncertain,
    CompetingStarImport,
    DeclarationNotFound,
    InternalDeclaration,
    StarImport,
    TargetSourceUnavailable,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash, Default)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "snake_case"))]
pub enum SiteKind {
    #[default]
    Import,
    Use,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "snake_case"))]
pub enum ReferenceKind {
    Import,
    StarImport,
    Use,
}

pub const REASON_KOTLIN: &str = "kotlin_sources_present";
pub const REASON_PARTIAL: &str = "package_dependencies_partial";
pub const REASON_SPLIT_PACKAGE: &str = "split_package";
pub const REASON_SPLIT_PACKAGE_RESOLVED: &str = "split_package_resolved";
pub const CODE_KOTLIN_SOURCE: &str = "kotlin_source";
pub const CODE_SOURCE_UNAVAILABLE: &str = "source_unavailable";
pub const CODE_MODULE_BOUNDARY_UNKNOWN: &str = "module_boundary_unknown";
pub const CODE_OUTSIDE_SCOPE_INCOMPLETE: &str = "outside_scope_incomplete";
pub const CODE_PACKAGE_HEADER_UNCLEAR: &str = "package_header_unclear";
pub const CODE_OUTSIDE_SCOPE_SOURCE_UNAVAILABLE: &str = "outside_scope_source_unavailable";
pub const CODE_SPLIT_PACKAGE: &str = "split_package";
pub const CLASS_REPOSITORY_MODULE: &str = "repository_module";
pub const CLASS_SPLIT_PACKAGE_MODULE: &str = "split_package_module";
pub const CLASS_STANDARD: &str = "standard";
pub const CLASS_EXTERNAL: &str = "external";

/// The module's byte length, module path and package name, separated by colons.
pub fn node_id(module: &str, name: &str) -> String {
    format!("{}:{module}:{name}", module.len())
}

/// Facts for one build. Lists may be in any order; files keep source-ordered facts.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Input {
    pub scope: Vec<String>,
    pub kotlin: Vec<String>,
    pub files: Vec<File>,
    pub outside: Vec<OutsideFile>,
    pub evidence: Vec<EvidenceFile>,
    pub selection_incomplete: bool,
    pub boundary_unknown: bool,
}

/// The complete graph. Lists are sorted; sites retain import order, then use order.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Graph {
    pub scope: Vec<String>,
    pub status: Status,
    pub reasons: Vec<String>,
    pub observed: Observed,
    pub packages: Vec<Package>,
    pub edges: Vec<Edge>,
    pub outside_scope_edges: Option<Vec<OutsideEdge>>,
    pub external: Vec<External>,
    pub cyclic_components: Vec<Vec<String>>,
    pub test_sources: Vec<TestSource>,
    pub non_package_files: Vec<String>,
    pub split_imports: Option<SplitCounts>,
    pub split_packages: Option<SplitPackages>,
    pub site_targets: SiteTargets,
    pub diagnostics: Vec<Diagnostic>,
    pub cycles: Cycles,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Observed {
    pub packages: usize,
    pub modules: usize,
    pub production_edges: usize,
    pub test_edges: usize,
    pub code_lines: usize,
}

/// A production node. Measures are computed even when status withholds publication.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Package {
    #[cfg_attr(test, serde(rename = "ID"))]
    pub id: String,
    pub name: String,
    pub module: String,
    pub files: Vec<String>,
    pub code_lines: usize,
    #[cfg_attr(test, serde(rename = "CE"))]
    pub ce: usize,
    #[cfg_attr(test, serde(rename = "CA"))]
    pub ca: usize,
    pub transitive_importers: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub layer: Layer,
    pub sites: Vec<Site>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Site {
    pub path: String,
    pub import_path: String,
    pub star: bool,
    pub r#static: bool,
    pub kind: SiteKind,
    pub position: Position,
    pub target: Target,
}

/// A resolved path or an unresolved reason. Other sites have neither.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Target {
    pub path: String,
    pub reason: Option<Reason>,
}

/// An edge outside the measured scope; it never contributes to graph measures.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct OutsideEdge {
    pub from: String,
    pub to: String,
    pub class: String,
    pub to_module: String,
    pub to_module_candidates: Vec<String>,
    pub to_package: String,
    pub layer: Layer,
    pub sites: Vec<Site>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct External {
    pub from: String,
    pub import_path: String,
    pub class: String,
    pub layer: Layer,
    pub sites: Vec<Site>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct TestSource {
    #[cfg_attr(test, serde(rename = "ID"))]
    pub id: String,
    pub name: String,
    pub module: String,
    pub files: Vec<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Layers {
    pub production: usize,
    pub test: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct SplitCounts {
    pub resolved: Layers,
    pub unresolved: Layers,
}

/// Decisions for shared package names, including every unresolved reference.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct SplitPackages {
    pub names: usize,
    pub uses: SplitCounts,
    pub use_edges: Layers,
    pub limit: Limit,
    pub unresolved_reasons: UnresolvedReasons,
    pub not_measured: Vec<String>,
    pub unresolved: Vec<UnresolvedRow>,
}

/// Unresolved production sites compared to max(1, floor(of_sites / 100)).
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Limit {
    pub unresolved_sites: usize,
    pub of_sites: usize,
    pub allowed_sites: usize,
    pub within: bool,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct UnresolvedReasons {
    pub ambiguous_declaration: usize,
    pub binding_uncertain: usize,
    pub competing_star_import: usize,
    pub declaration_not_found: usize,
    pub internal_declaration: usize,
    pub star_import: usize,
    pub target_source_unavailable: usize,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct UnresolvedRow {
    pub from: String,
    pub layer: Layer,
    pub kind: ReferenceKind,
    pub package: String,
    pub name: String,
    pub reason: Reason,
    pub candidate_modules: Vec<String>,
    pub sites: Vec<SplitSite>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct SplitSite {
    pub path: String,
    pub line: usize,
    pub column: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct SiteTargets {
    pub sites: Layers,
    pub resolved: Layers,
    pub unresolved: Layers,
    pub reasons: TargetReasons,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct TargetReasons {
    pub ambiguous_declaration: usize,
    pub declaration_not_found: usize,
    pub star_import: usize,
    pub target_source_unavailable: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Diagnostic {
    pub code: String,
    pub path: String,
    pub package: Option<String>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Cycles {
    pub components: Vec<Component>,
    pub test_edges_in_components: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Component {
    #[cfg_attr(test, serde(rename = "ID"))]
    pub id: String,
    pub size: usize,
    pub lines: usize,
    pub packages: Vec<String>,
    pub mutual_pairs: Vec<Pair>,
    pub top_holders: Vec<TopHolder>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Pair {
    pub a: String,
    pub b: String,
    #[cfg_attr(test, serde(rename = "AToB"))]
    pub a_to_b: Direction,
    #[cfg_attr(test, serde(rename = "BToA"))]
    pub b_to_a: Direction,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Direction {
    pub sites: usize,
    pub holders: Vec<Holder>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Holder {
    pub from_file: String,
    pub to_file: String,
    pub lines: Vec<usize>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct TopHolder {
    pub file: String,
    pub pairs: usize,
    pub sites: usize,
}

impl Target {
    pub fn resolved(&self) -> bool {
        !self.path.is_empty()
    }
}
impl Layers {
    pub(super) fn add(&mut self, layer: Layer) {
        match layer {
            Layer::Production => self.production += 1,
            Layer::Test => self.test += 1,
        }
    }
}
impl SplitCounts {
    pub(super) fn add(&mut self, layer: Layer, resolved: bool) {
        if resolved {
            self.resolved.add(layer);
        } else {
            self.unresolved.add(layer);
        }
    }
}
impl UnresolvedReasons {
    pub(super) fn add(&mut self, reason: Reason) {
        match reason {
            Reason::AmbiguousDeclaration => self.ambiguous_declaration += 1,
            Reason::BindingUncertain => self.binding_uncertain += 1,
            Reason::CompetingStarImport => self.competing_star_import += 1,
            Reason::DeclarationNotFound => self.declaration_not_found += 1,
            Reason::InternalDeclaration => self.internal_declaration += 1,
            Reason::StarImport => self.star_import += 1,
            Reason::TargetSourceUnavailable => self.target_source_unavailable += 1,
        }
    }
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Partial => "partial",
            Self::Unavailable => "unavailable",
        }
    }
}

impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::AmbiguousDeclaration => "ambiguous_declaration",
            Self::BindingUncertain => "binding_uncertain",
            Self::CompetingStarImport => "competing_star_import",
            Self::DeclarationNotFound => "declaration_not_found",
            Self::InternalDeclaration => "internal_declaration",
            Self::StarImport => "star_import",
            Self::TargetSourceUnavailable => "target_source_unavailable",
        }
    }
}

impl SiteKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::Use => "use",
        }
    }
}

impl ReferenceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Import => "import",
            Self::StarImport => "star_import",
            Self::Use => "use",
        }
    }
}
