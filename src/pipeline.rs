//! Selection → parallel facts → graph → reach → explanation → document.
mod gather;
use crate::{explain, facts::Layer, graph, reach, report, scan};
use gather::{Gathered, gather};
use std::{ffi::OsString, fmt, path::PathBuf};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Command {
    Measure,
    Graph,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Request {
    pub command: Command,
    pub root: PathBuf,
    pub modules: Vec<OsString>,
    pub limit: usize,
    pub workers: usize,
}
#[derive(Debug)]
pub struct Outcome {
    pub document: Vec<u8>,
    pub status: graph::Status,
    pub reasons: Vec<String>,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ErrorCode {
    InvalidRoot,
    InvalidModule,
    UnsupportedPathEncoding,
    InputTooLarge,
    InternalError,
}
impl ErrorCode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InvalidRoot => "invalid_root",
            Self::InvalidModule => "invalid_module",
            Self::UnsupportedPathEncoding => "unsupported_path_encoding",
            Self::InputTooLarge => "input_too_large",
            Self::InternalError => "internal_error",
        }
    }
}
#[derive(Debug)]
pub struct Error {
    pub code: ErrorCode,
    pub text: String,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.text)
    }
}
impl std::error::Error for Error {}
fn internal(err: impl fmt::Display) -> Error {
    Error { code: ErrorCode::InternalError, text: err.to_string() }
}

pub fn run(request: &Request) -> Result<Outcome, Error> {
    let selection = scan::walk(&request.root, &request.modules).map_err(|e| Error {
        code: match e.code {
            scan::ErrorCode::InvalidRoot => ErrorCode::InvalidRoot,
            scan::ErrorCode::InvalidModule => ErrorCode::InvalidModule,
            scan::ErrorCode::UnsupportedPathEncoding => ErrorCode::UnsupportedPathEncoding,
        },
        text: e.text,
    })?;
    let facts = gather(&selection, request.workers)?;
    render(request, &facts)
}
fn render(request: &Request, facts: &Gathered) -> Result<Outcome, Error> {
    document(request, &graph::build(&facts.input), facts)
}
fn document(request: &Request, g: &graph::Graph, facts: &Gathered) -> Result<Outcome, Error> {
    let omitted = reach::omit(reach::OmitBasis {
        selection_complete: !facts.input.selection_incomplete,
        module_boundary_known: !facts.input.boundary_unknown,
        only_source_unavailable: g.only_source_unavailable(),
        production_files: facts.production_files,
        failed_files: facts.failed_files,
    });
    let stand = g.measures_stand(omitted.is_some());
    let result = reach::measure(&reach_input(g, stand)).map_err(|e| match e {
        reach::Error::InputTooLarge => {
            Error { code: ErrorCode::InputTooLarge, text: e.to_string() }
        }
        _ => internal(e),
    })?;
    let bytes = match request.command {
        Command::Measure => {
            let explanation = explain::explain(g, &result, omitted).map_err(internal)?;
            report::Measure {
                graph: g,
                files: &facts.files,
                dependencies: &result,
                explanation: &explanation,
                limit: request.limit,
            }
            .bytes()
        }
        Command::Graph => report::Graph { graph: g, measures_stand: stand }.bytes(),
    }
    .map_err(internal)?;
    Ok(Outcome { document: bytes, status: g.status, reasons: g.reasons.clone() })
}
fn reach_input(g: &graph::Graph, tolerated: bool) -> reach::Input {
    reach::Input {
        status: match g.status {
            graph::Status::Complete => reach::GraphStatus::Complete,
            graph::Status::Partial => reach::GraphStatus::Partial,
            graph::Status::Unavailable => reach::GraphStatus::Unavailable,
        },
        tolerated,
        nodes: g
            .packages
            .iter()
            .map(|p| reach::Node {
                id: p.id.clone(),
                weight: p.code_lines as u64,
                transitive_importers: p.transitive_importers,
            })
            .collect(),
        edges: g
            .edges
            .iter()
            .filter(|e| e.layer == Layer::Production)
            .map(|e| reach::Edge { from: e.from.clone(), to: e.to.clone() })
            .collect(),
    }
}

#[cfg(test)]
mod tests;
