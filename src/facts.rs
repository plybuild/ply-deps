//! Plain values shared by selection, parsing and graph construction.

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "snake_case"))]
pub enum Layer {
    #[default]
    Production,
    Test,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Source {
    pub path: String,
    pub module: String,
    pub dir: String,
    pub name: String,
    pub layer: Layer,
}

/// A span in original bytes. Lines and byte columns are one-based.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Position {
    pub line: usize,
    pub column: usize,
    pub offset: usize,
    pub end_offset: usize,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Import {
    pub path: String,
    pub r#static: bool,
    pub star: bool,
    pub position: Position,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct NameUse {
    pub name: String,
    pub position: Position,
    pub expression_head: bool,
    pub member_context: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
pub enum BindingKind {
    #[cfg_attr(test, serde(rename = "type"))]
    Type,
    #[cfg_attr(test, serde(rename = "var"))]
    Variable,
}

/// A declaration visible in the half-open byte interval [start, end).
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Binding {
    pub name: String,
    pub kind: BindingKind,
    pub start: usize,
    pub end: usize,
    pub uncertain: bool,
    pub member: bool,
}

/// Facts in source order; an empty package denotes the default package.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct Parsed {
    pub package: String,
    pub top_level_types: Vec<String>,
    pub no_declarations: bool,
    pub code_lines: usize,
    pub imports: Vec<Import>,
    pub uses: Vec<NameUse>,
    pub bindings: Vec<Binding>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct File {
    #[cfg_attr(test, serde(flatten))]
    pub source: Source,
    #[cfg_attr(test, serde(flatten))]
    pub parsed: Parsed,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "snake_case"))]
pub enum Cause {
    Excluded,
    Unreadable,
    Unparsed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct EvidenceFile {
    #[cfg_attr(test, serde(flatten))]
    pub source: Source,
    pub header_package: String,
    pub cause: Cause,
    pub outside: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(test, derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(test, serde(rename_all = "PascalCase"))]
pub struct OutsideFile {
    #[cfg_attr(test, serde(flatten))]
    pub source: Source,
    pub package: String,
    pub parsed: bool,
    pub top_level_types: Vec<String>,
    pub no_declarations: bool,
}

impl Layer {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Production => "production",
            Self::Test => "test",
        }
    }
}
