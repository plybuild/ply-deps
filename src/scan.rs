//! File selection and loading. This is the only production module that reads files.
use crate::facts::Source;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorCode {
    InvalidRoot,
    InvalidModule,
    UnsupportedPathEncoding,
}
#[derive(Debug)]
pub struct Error {
    pub code: ErrorCode,
    pub text: String,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Reason {
    IgnoredName,
    Symlink,
    GeneratedFile,
    InvalidPath,
    NotRegularFile,
    ReadError,
}
impl Reason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::IgnoredName => "ignored_name",
            Self::Symlink => "symlink",
            Self::GeneratedFile => "generated_file",
            Self::InvalidPath => "invalid_path",
            Self::NotRegularFile => "not_regular_file",
            Self::ReadError => "read_error",
        }
    }
    pub fn excluded(self) -> bool {
        matches!(self, Self::IgnoredName | Self::Symlink | Self::GeneratedFile)
    }
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Candidate {
    pub source: Source,
    pub in_scope: bool,
    pub reason: Option<Reason>,
}
#[derive(Debug)]
pub struct Selection {
    root: PathBuf,
    pub modules: Vec<String>,
    pub candidates: Vec<Candidate>,
    pub kotlin: Vec<String>,
    pub unreadable_directories: Vec<String>,
    pub boundary_unknown: bool,
}
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Loaded {
    pub reason: Option<Reason>,
    pub content: Option<Vec<u8>>,
    pub header_package: String,
}

mod header;
use header::{generated, package_header};
use std::{
    ffi::{OsStr, OsString},
    fmt, fs,
    path::Component,
};

impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRoot => "invalid_root",
            Self::InvalidModule => "invalid_module",
            Self::UnsupportedPathEncoding => "unsupported_path_encoding",
        }
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.text)
    }
}
impl std::error::Error for Error {}
impl Selection {
    /// Recheck the file and all directories immediately before reading.
    pub fn load(&self, candidate: &Candidate) -> Loaded {
        if let Some(reason) = candidate.reason.or_else(|| self.inspect(&candidate.source.path)) {
            return Loaded { reason: Some(reason), ..Loaded::default() };
        }
        let Ok(content) = fs::read(self.root.join(&candidate.source.path)) else {
            return Loaded { reason: Some(Reason::ReadError), ..Loaded::default() };
        };
        if generated(&content) {
            return Loaded {
                reason: Some(Reason::GeneratedFile),
                header_package: package_header(&content).unwrap_or_default(),
                content: None,
            };
        }
        if !candidate.in_scope
            && let Some(header_package) = package_header(&content)
        {
            return Loaded { header_package, ..Loaded::default() };
        }
        Loaded { content: Some(content), ..Loaded::default() }
    }
    fn inspect(&self, relative: &str) -> Option<Reason> {
        let parts: Vec<_> = relative.split('/').collect();
        let mut path = self.root.clone();
        for (i, part) in parts.iter().enumerate() {
            path.push(part);
            let Ok(info) = fs::symlink_metadata(&path) else {
                return Some(Reason::ReadError);
            };
            if info.is_symlink() {
                return Some(Reason::Symlink);
            }
            if i + 1 < parts.len() && !info.is_dir() {
                return Some(Reason::ReadError);
            }
            if i + 1 == parts.len() && !info.is_file() {
                return Some(Reason::NotRegularFile);
            }
        }
        None
    }
}

/// Resolve the root, validate modules, and walk the whole root without reading content.
pub fn walk(root: impl AsRef<Path>, modules: &[OsString]) -> Result<Selection, Error> {
    let root = root.as_ref();
    let invalid = |text: String| Error { code: ErrorCode::InvalidRoot, text };
    if root.as_os_str().is_empty() {
        return Err(invalid("the root is empty".into()));
    }
    let alias = if root.is_absolute() {
        normalize(root)
    } else {
        normalize(&std::env::current_dir().map_err(|e| invalid(e.to_string()))?.join(root))
    };
    let resolved = fs::canonicalize(&alias).map_err(|e| invalid(e.to_string()))?;
    if !resolved.is_dir() {
        return Err(invalid("the root is not a directory".into()));
    }
    let scope = module_scope(&resolved, &alias, modules)?;
    let mut walker = Walker::default();
    walker.walk(Path::new("."), &mut |p| directory(&resolved.join(p)));
    walker.selection(resolved, scope)
}
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            _ => out.push(part.as_os_str()),
        }
    }
    out
}
fn module_scope(root: &Path, alias: &Path, modules: &[OsString]) -> Result<Vec<String>, Error> {
    let mut scope = vec![];
    for module in modules {
        let invalid = |message: &str| Error {
            code: ErrorCode::InvalidModule,
            text: format!("{}: {message}", module.to_string_lossy()),
        };
        let module = module.to_str().ok_or_else(|| invalid("not a module path"))?;
        if module.is_empty() || module.contains(['\\', '\0']) {
            return Err(invalid("not a module path"));
        }
        let absolute = normalize(&root.join(module));
        let relative = absolute
            .strip_prefix(root)
            .or_else(|_| absolute.strip_prefix(alias))
            .map_err(|_| invalid("outside the root"))?;
        if relative.as_os_str().is_empty() {
            return Err(invalid("the root is not a module of itself"));
        }
        if relative.components().any(|c| ignored_directory(c.as_os_str())) {
            return Err(invalid("in an ignored directory"));
        }
        if in_build_directory(&relative.join("pom.xml")) {
            return Err(invalid("in a build directory"));
        }
        let mut path = root.to_path_buf();
        for part in relative.components() {
            path.push(part);
            if !fs::symlink_metadata(&path).is_ok_and(|info| info.is_dir()) {
                return Err(invalid("not a directory under the root without symlinks"));
            }
        }
        if !fs::symlink_metadata(path.join("pom.xml")).is_ok_and(|info| info.is_file()) {
            return Err(invalid("no regular file pom.xml"));
        }
        scope.push(relative.to_str().ok_or_else(|| invalid("not a module path"))?.to_owned());
    }
    scope.sort();
    scope.dedup();
    Ok(scope)
}

#[derive(Clone, Copy)]
enum EntryKind {
    Directory,
    Regular,
    Symlink,
    Other,
}
struct Entry {
    name: OsString,
    kind: EntryKind,
}
struct Directory {
    entries: Vec<Entry>,
    failed: bool,
}
fn directory(path: &Path) -> Directory {
    let mut out = Directory { entries: vec![], failed: false };
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(_) => {
            out.failed = true;
            return out;
        }
    };
    for entry in entries {
        let Ok(entry) = entry else {
            out.failed = true;
            continue;
        };
        let kind = match entry.file_type() {
            Ok(t) if t.is_dir() => EntryKind::Directory,
            Ok(t) if t.is_symlink() => EntryKind::Symlink,
            Ok(t) if t.is_file() => EntryKind::Regular,
            Ok(_) => EntryKind::Other,
            Err(_) => {
                out.failed = true;
                continue;
            }
        };
        out.entries.push(Entry { name: entry.file_name(), kind });
    }
    out
}
#[derive(Default)]
struct Walker {
    poms: Vec<PathBuf>,
    boundary_unknown: bool,
    unreadable: Vec<PathBuf>,
    java: Vec<(PathBuf, bool)>,
    kotlin: Vec<PathBuf>,
}
impl Walker {
    fn walk(&mut self, relative: &Path, read_dir: &mut impl FnMut(&Path) -> Directory) {
        let mut pending = vec![relative.to_path_buf()];
        while let Some(relative) = pending.pop() {
            let mut dir = read_dir(&relative);
            if dir.failed {
                self.unreadable.push(relative.to_path_buf());
            }
            dir.entries.sort_by(|a, b| a.name.cmp(&b.name));
            let start = pending.len();
            for entry in dir.entries {
                let path = if relative == Path::new(".") {
                    PathBuf::from(&entry.name)
                } else {
                    relative.join(&entry.name)
                };
                let is_dir = matches!(entry.kind, EntryKind::Directory);
                if entry.name == "pom.xml" && !is_dir && !in_build_directory(&path) {
                    if matches!(entry.kind, EntryKind::Regular) {
                        self.poms.push(relative.to_path_buf());
                    } else {
                        self.boundary_unknown = true;
                    }
                }
                if is_dir {
                    if !ignored_directory(&entry.name) {
                        pending.push(path);
                    }
                    continue;
                }
                if in_build_directory(&path) {
                    continue;
                }
                // A leading dot is still an extension separator, including `.java`.
                let name = entry.name.as_encoded_bytes();
                if name.ends_with(b".kt") {
                    self.kotlin.push(path);
                } else if name.ends_with(b".java") {
                    self.java.push((path, matches!(entry.kind, EntryKind::Symlink)));
                }
            }
            pending[start..].reverse();
        }
    }

    fn selection(mut self, root: PathBuf, modules: Vec<String>) -> Result<Selection, Error> {
        self.java.sort_by(|a, b| a.0.as_os_str().cmp(b.0.as_os_str()));
        self.kotlin.sort_by(|a, b| a.as_os_str().cmp(b.as_os_str()));
        self.unreadable.sort_by(|a, b| a.as_os_str().cmp(b.as_os_str()));
        let mut paths: Vec<_> = self
            .kotlin
            .iter()
            .chain(&self.unreadable)
            .chain(self.java.iter().map(|c| &c.0))
            .collect();
        paths.sort_by(|a, b| a.as_os_str().cmp(b.as_os_str()));
        // Validate all emitted paths before handing Kotlin or candidates to callers.
        for p in paths {
            if p.to_str().is_none() {
                return Err(Error {
                    code: ErrorCode::UnsupportedPathEncoding,
                    text: format!("{} is not valid UTF-8", p.to_string_lossy()),
                });
            }
        }
        let mut candidates = vec![];
        for (path, symlink) in self.java {
            let text = path.to_str().unwrap();
            let name = path.file_name().unwrap().to_str().unwrap();
            let dir = path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
                .to_str()
                .unwrap();
            let module = self
                .poms
                .iter()
                .filter(|p| path.starts_with(p) && p.as_path() != Path::new("."))
                .max_by_key(|p| p.as_os_str().len())
                .and_then(|p| p.to_str())
                .unwrap_or(".");
            let reason = if name.starts_with(['.', '_']) {
                Some(Reason::IgnoredName)
            } else if symlink {
                Some(Reason::Symlink)
            } else if text.contains('\\') {
                Some(Reason::InvalidPath)
            } else {
                None
            };
            let in_scope =
                modules.is_empty() || modules.iter().any(|m| text.starts_with(&format!("{m}/")));
            candidates.push(Candidate {
                source: Source {
                    path: text.into(),
                    module: module.into(),
                    dir: dir.into(),
                    name: name.into(),
                    layer: if format!("/{text}").contains("/src/test/") {
                        crate::facts::Layer::Test
                    } else {
                        crate::facts::Layer::Production
                    },
                },
                in_scope,
                reason,
            });
        }
        Ok(Selection {
            root,
            modules,
            candidates,
            kotlin: self
                .kotlin
                .into_iter()
                .map(|p| p.into_os_string().into_string().unwrap())
                .collect(),
            unreadable_directories: self
                .unreadable
                .into_iter()
                .map(|p| p.into_os_string().into_string().unwrap())
                .collect(),
            boundary_unknown: self.boundary_unknown,
        })
    }
}
fn ignored_directory(name: &OsStr) -> bool {
    name.as_encoded_bytes().starts_with(b".")
        || matches!(name.to_str(), Some("vendor" | "node_modules" | "testdata"))
}
fn in_build_directory(file: &Path) -> bool {
    for part in file.parent().unwrap_or(Path::new("")).components() {
        if part.as_os_str() == "src" {
            return false;
        }
        if part.as_os_str() == "target" || part.as_os_str() == "build" {
            return true;
        }
    }
    false
}
#[cfg(test)]
mod tests;
