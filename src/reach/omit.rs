/// What R-OMIT reads. P is the production files of the selection that are not
/// excluded, and F those of them that failed, whatever the reason.
#[derive(Clone, Copy, Debug)]
pub struct OmitBasis {
    /// No directory failed.
    pub selection_complete: bool,
    /// No module marker of unknown kind.
    pub module_boundary_known: bool,
    /// Every diagnostic of the graph except split_package is
    /// source_unavailable.
    pub only_source_unavailable: bool,
    /// |P|.
    pub production_files: usize,
    /// |F|.
    pub failed_files: usize,
}

/// The numbers are calculated as if `files` of the `of_files` production
/// files did not exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Omitted {
    pub files: usize,
    pub of_files: usize,
}

/// R-OMIT. It is None when the rule does not hold; otherwise the failed files
/// are tolerated: the graph measures stand, and the numbers are calculated
/// without the files.
pub fn omit(basis: OmitBasis) -> Option<Omitted> {
    let nothing_else_is_missing =
        basis.selection_complete && basis.module_boundary_known && basis.only_source_unavailable;
    let within_the_limit =
        (1..=(basis.production_files / 100).max(1)).contains(&basis.failed_files);
    (nothing_else_is_missing && within_the_limit)
        .then_some(Omitted { files: basis.failed_files, of_files: basis.production_files })
}

#[cfg(test)]
mod tests {
    use super::*;

    // R-OMIT: failed production files are tolerated up to max(1, ⌊|P|/100⌋),
    // and only when nothing else is missing.
    #[test]
    fn omissions_are_tolerated_within_the_limit() {
        let holds = |production_files, failed_files| OmitBasis {
            selection_complete: true,
            module_boundary_known: true,
            only_source_unavailable: true,
            production_files,
            failed_files,
        };
        let omitted = |files, of_files| Some(Omitted { files, of_files });
        for (name, basis, want) in [
            ("one of two", holds(2, 1), omitted(1, 2)),
            ("one of one", holds(1, 1), omitted(1, 1)),
            ("no failed file", holds(2, 0), None),
            ("no file at all", holds(0, 0), None),
            ("two of three", holds(3, 2), None),
            ("one of 199", holds(199, 1), omitted(1, 199)),
            ("two of 199", holds(199, 2), None),
            ("two of 200", holds(200, 2), omitted(2, 200)),
            ("three of 200", holds(200, 3), None),
            ("three of 399", holds(399, 3), omitted(3, 399)),
            ("four of 399", holds(399, 4), None),
            (
                "the selection is incomplete",
                OmitBasis { selection_complete: false, ..holds(2, 1) },
                None,
            ),
            (
                "the module boundary is unknown",
                OmitBasis { module_boundary_known: false, ..holds(2, 1) },
                None,
            ),
            (
                "another diagnostic",
                OmitBasis { only_source_unavailable: false, ..holds(2, 1) },
                None,
            ),
        ] {
            assert_eq!(omit(basis), want, "{name}");
        }
    }
}
