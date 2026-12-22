---
name: ply-deps
description: Measure Java package dependency reach and cycles with ply-deps, explain what limits its D score, or compare dependencies before and after a code change.
---

# Measure and explain package dependencies

Lead every report to the human with D on its 1–10 scale, using
`dependencies.value.display`, plus `graph.status` and `dependencies.status`.
If D is null, report that no score is available and give the status reason.
The score is the human's output; use the rest of the JSON as working evidence
for investigation and comparison.

R is the share of production code that a change to one production line can
affect on average. It adds the reach within the line's own package (`own`)
and the reach into packages that import it directly or indirectly (`importers`).
D turns R into an experimental, uncalibrated score from 1 to 10. Lower R gives
higher D. D is 10 at R ≤ 10%, 9 at 25%, and 1 at 100%. See the
[README](https://github.com/plybuild/ply-deps#ply-deps) for the formula.

There is no D below 10,000 production code lines. If the scan finds a
`.kt` file, even outside the selected modules, it stops before analyzing
source code. The graph is `unavailable` with reason `kotlin_sources_present`,
and D is null.

1. Establish the requested root and scope. Run `ply-deps version` and record
   it with the source revision or working-tree state. Run
   `ply-deps measure <root> [<module>...]`, replacing the placeholders.
   Modules are directories under the root with a `pom.xml`; omit them for the
   whole repository. For one module, pass its directory as `<root>` instead.
   Module scope and module-as-root are not comparable: they use different
   graph boundaries. Keep the same root and scope for every comparison.
2. Capture stdout, stderr and the exit code separately. Exit 0 means a complete
   graph, not that D meets its target. At exit 1, read the JSON and its reasons.
   At exit 2, correct the arguments using stderr and `ply-deps help`. At exit 3,
   discard stdout and report the error before attempting to interpret a score.
3. Before interpreting any result, read `graph.status` and `graph.reasons`,
   then `dependencies.status` and `dependencies.reasons`. D exists only when
   the latter is `measured`.
   `not_applicable` means fewer than 10,000 production code lines; `null` is
   not zero. For partial results, inspect `dependencies.omitted`,
   `dependencies.unresolved`, `files.unmeasured`, `graph.diagnostics` and
   `graph.split_packages`. Account for their effect on the comparison: unresolved
   references make D an upper bound. A newly missing part of the graph is not
   evidence of improvement.
4. Start with `cycles.components.items`: use `top_holders` and `mutual_pairs`
   to choose edges to investigate. Follow `a_to_b.holders` and `b_to_a.holders`;
   `from_file`, `to_file` and `lines` locate the evidence. Read the class holding
   the edge and establish why the dependency exists before identifying a
   responsibility to move or a dependency to invert. A null `to_file` is
   unresolved evidence; do not invent a target.
5. Use `packages.items` in cost order to compare `own_term` with
   `importers_term`. Packages in the same cyclic component have equal reach;
   within a large cycle, this ranking therefore orders packages by size.
   Do not chase that ranking as a list of cuts; investigate the holders.
6. Use `measure` first: `graph` output can be very large. For longer cycles
   without a mutual pair, or when full sites are needed, run
   `ply-deps graph <root> [<module>...]`. Check its top-level `status` and
   `reasons`, then filter production `edges` and their `sites` to the package
   IDs under investigation before reading the output.
7. Check `truncated` on every list used as evidence. Rerun `measure` with a
   larger `--limit N` before the root when needed (default 10, maximum 1000000).
   Holder line lists and unresolved-reference site lists stay capped at 20;
   use `graph` for all sites. Scores and totals already include the full data.
   `--workers N` also goes before the root (1–256, default CPU count capped at
   256); it changes parallelism, not output bytes.
8. A single cut often gives little or no gain because other paths remain.
   Measure its effect before recommending it; if a trial is outside the
   authorized scope, label the benefit unverified. For a requested change,
   measure before editing and after verification with the same binary version,
   root scope and list limit. Preserve both results outside tracked source.
   Check status and measurement coverage again. Before
   attributing a higher D to reduced coupling, check whether the diff moved
   dependencies into unmeasured forms, such as fully qualified names without
   imports or inherited member names. A complete graph is complete for this
   model; unchanged source coupling is not an improvement.
   For before/after comparison, use D with supporting evidence from
   `limited_by`, `R`, `own` and `importers`. The target is D = 9.
   Compare `exact` fractions:
   D's `display` rounds down to one decimal, while R's is a percentage. `limited_by` is `own` for dominant package
   size, `importers` for dominant importer reach, `both` for equal terms, or
   `none` at D = 10.
   Report D before/after. Keep R, package and cycle changes, and source evidence
   for the proposed or completed cut in your working notes. Make code changes
   only within the user's requested scope. Finish when both measurements are
   accounted for, or state exactly why a comparison is unavailable.

Try the workflow from a clone using only the bundled examples:

```sh
ply-deps measure --limit 1 --workers 2 testdata/golden/01-reach-hand/tree
ply-deps measure testdata/golden/04-cycle-pair/tree
ply-deps graph testdata/golden/04-cycle-pair/tree
```

The first result has D `5.7`, `limited_by: "own"` and a truncated package
list headed by `core`. The cycle fixture has no D because it is below the
minimum size; use its holders to investigate the cycle without inventing a score.
