use super::{Error, ErrorCode, internal};
use crate::{
    facts::{self, Cause, Layer},
    graph, javafacts, report, scan,
};
use std::{
    collections::HashMap,
    sync::atomic::{AtomicUsize, Ordering},
    thread,
};

#[derive(Clone, Debug, Default)]
pub(super) struct Gathered {
    pub input: graph::Input,
    pub files: report::Files,
    pub production_files: usize,
    pub failed_files: usize,
}
#[derive(Clone, Debug, Default)]
struct Read {
    reason: Option<scan::Reason>,
    header: String,
    unparsed: bool,
    parsed: facts::Parsed,
}

pub(super) fn gather(selection: &scan::Selection, workers: usize) -> Result<Gathered, Error> {
    if !selection.kotlin.is_empty() {
        return Ok(Gathered {
            input: graph::Input {
                scope: selection.modules.clone(),
                kotlin: selection.kotlin.clone(),
                ..Default::default()
            },
            files: report::Files {
                unreadable_directories: selection.unreadable_directories.clone(),
                ..Default::default()
            },
            ..Default::default()
        });
    }
    let mut reads = vec![Read::default(); selection.candidates.len()];
    let all: Vec<_> = (0..reads.len()).collect();
    read_all(selection, &mut reads, &all, workers, false)?;
    let mut out = assemble(selection, &reads);
    let index: HashMap<_, _> =
        selection.candidates.iter().enumerate().map(|(i, c)| (&c.source.path, i)).collect();
    let readers: Vec<_> = graph::name_readers(&out.input).iter().map(|p| index[p]).collect();
    if !readers.is_empty() {
        read_all(selection, &mut reads, &readers, workers, true)?;
        out = assemble(selection, &reads);
    }
    if !selection.modules.is_empty()
        && out.files.production + out.files.test + out.files.unmeasured.len() == 0
    {
        return Err(Error {
            code: ErrorCode::InvalidModule,
            text: "the modules have no .java file that is not excluded".into(),
        });
    }
    Ok(out)
}

// Workers own their parser and result slots. Joining and then ordering by path
// makes both the facts and the first reported failure independent of scheduling.
fn read_all(
    selection: &scan::Selection,
    reads: &mut [Read],
    indexes: &[usize],
    workers: usize,
    names: bool,
) -> Result<(), Error> {
    let next = AtomicUsize::new(0);
    let results = thread::scope(|scope| {
        let mut handles = Vec::new();
        for _ in 0..workers.min(indexes.len()).max(1) {
            handles.push(scope.spawn(|| {
                let mut reader = javafacts::Reader::new().map_err(internal)?;
                let mut results = Vec::new();
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&i) = indexes.get(at) else {
                        break;
                    };
                    results.push((
                        i,
                        read_one(selection, &mut reader, &selection.candidates[i], names),
                    ));
                }
                Ok::<_, Error>(results)
            }));
        }
        // Join every worker even when one fails, so no thread outlives the run.
        handles
            .into_iter()
            .map(|h| h.join().map_err(|_| internal("a parsing worker panicked")).and_then(|r| r))
            .collect::<Vec<_>>()
    });
    let mut ordered = Vec::new();
    for result in results {
        ordered.extend(result?);
    }
    ordered.sort_by_key(|(i, _)| *i);
    for (i, read) in ordered {
        reads[i] = read?;
    }
    Ok(())
}
fn read_one(
    selection: &scan::Selection,
    reader: &mut javafacts::Reader,
    c: &scan::Candidate,
    names: bool,
) -> Result<Read, Error> {
    let loaded = selection.load(c);
    if loaded.reason.is_some() || (!c.in_scope && !loaded.header_package.is_empty()) {
        return Ok(Read {
            reason: loaded.reason,
            header: loaded.header_package,
            ..Default::default()
        });
    }
    match reader.read(loaded.content.as_deref().unwrap_or_default(), names && c.in_scope) {
        Ok(parsed) => Ok(Read { parsed, ..Default::default() }),
        Err(javafacts::Error::Parse) => Ok(Read { unparsed: true, ..Default::default() }),
        Err(e) => Err(internal(e)),
    }
}
fn assemble(selection: &scan::Selection, reads: &[Read]) -> Gathered {
    let mut out = Gathered {
        input: graph::Input {
            scope: selection.modules.clone(),
            selection_incomplete: !selection.unreadable_directories.is_empty(),
            boundary_unknown: selection.boundary_unknown,
            ..Default::default()
        },
        files: report::Files {
            unreadable_directories: selection.unreadable_directories.clone(),
            ..Default::default()
        },
        ..Default::default()
    };
    for (c, r) in selection.candidates.iter().zip(reads) {
        if let Some(reason) = r.reason {
            if reason.excluded() {
                if c.in_scope {
                    match reason {
                        scan::Reason::GeneratedFile => out.files.excluded.generated_file += 1,
                        scan::Reason::IgnoredName => out.files.excluded.ignored_name += 1,
                        scan::Reason::Symlink => out.files.excluded.symlink += 1,
                        _ => unreachable!(),
                    }
                }
                out.fail(c, "", Cause::Excluded, &r.header);
            } else {
                out.fail(c, reason.as_str(), Cause::Unreadable, "");
            }
        } else if r.unparsed {
            out.fail(c, "parse_error", Cause::Unparsed, "");
        } else if c.in_scope {
            out.input
                .files
                .push(facts::File { source: c.source.clone(), parsed: r.parsed.clone() });
            if c.source.layer == Layer::Production {
                out.files.production += 1;
                out.production_files += 1;
            } else {
                out.files.test += 1;
            }
        } else {
            out.input.outside.push(if !r.header.is_empty() {
                facts::OutsideFile {
                    source: c.source.clone(),
                    package: r.header.clone(),
                    parsed: false,
                    top_level_types: vec![],
                    no_declarations: false,
                }
            } else {
                facts::OutsideFile {
                    source: c.source.clone(),
                    package: r.parsed.package.clone(),
                    parsed: true,
                    top_level_types: r.parsed.top_level_types.clone(),
                    no_declarations: r.parsed.no_declarations,
                }
            });
        }
    }
    out
}
impl Gathered {
    fn fail(&mut self, c: &scan::Candidate, reason: &str, cause: Cause, header: &str) {
        self.input.evidence.push(facts::EvidenceFile {
            source: c.source.clone(),
            header_package: header.into(),
            cause,
            outside: !c.in_scope,
        });
        if !c.in_scope || cause == Cause::Excluded {
            return;
        }
        self.files.unmeasured.push(report::Unmeasured {
            path: c.source.path.clone(),
            category: c.source.layer.as_str().into(),
            reason: reason.into(),
        });
        if c.source.layer == Layer::Production {
            self.production_files += 1;
            self.failed_files += 1;
        }
    }
}
