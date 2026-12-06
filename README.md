# ply-deps

ply-deps measures reach and cycles between packages in Java source code. It
reads source files, builds a package dependency graph from imports and resolved
references into packages shared across modules, and writes JSON for agents and scripts.
It is designed for use by agents, not directly by humans.

ply-deps is made by [Codify Consulting AS](https://codify-consulting.no).
The code is written with AI agents (Claude and Codex) under human direction and review.

A package's **reach** is the fraction of production code in that package and
in all packages that depend on it, directly or transitively. **R** is the weighted
average of these reaches: each package contributes `share × reach`, using its
share of production code lines as the weight. Test edges and external
dependencies do not contribute to R. Reach builds on *propagation cost*
(MacCormack, Rusnak and Baldwin, 2006), weighted by production code lines so
that large central packages count more.

**D** turns R into a score from **1 to 10**, with a target of **9**. Lower reach
gives a higher score: D is 10 at R ≤ 10%, 9 at 25%, and 1 at 100%, with straight
lines between those anchors. A score of 9 means that, on average, a production
code line can affect at most a quarter of the production code. Below 10,000
production code lines, shares are too coarse to be meaningful, so no score is
given. The scale is **experimental and not calibrated**.
Use the change in D for the same scope and tool version, together with its
explanation, rather than judging code by the number alone.

See [measured Java examples](docs/examples.md) for dependency problems and fixes,
and [the ThingsBoard benchmark](docs/performance.md) for timing, hardware and
repeatable commands.

## Install

Download the archive and its matching `.sha256` file from
[GitHub Releases](https://github.com/plybuild/ply-deps/releases):

| Platform | Archive |
|---|---|
| macOS, Apple silicon (arm64) | `ply-deps-<tag>-aarch64-apple-darwin.tar.gz` |
| Linux, x86_64 (Ubuntu 24.04 or newer) | `ply-deps-<tag>-x86_64-unknown-linux-gnu.tar.gz` |

In the download directory, set `archive` to the file you downloaded. For example,
for macOS and tag `v1.0.0`:

```sh
archive=ply-deps-v1.0.0-aarch64-apple-darwin.tar.gz
```

Verify the checksum before extracting. On macOS:

```sh
shasum -a 256 -c "$archive.sha256"
```

On Linux:

```sh
sha256sum -c "$archive.sha256"
```

After verification reports `OK`, extract and install:

```sh
tar -xzf "$archive"
mkdir -p "$HOME/.local/bin"
install -m 755 ply-deps "$HOME/.local/bin/ply-deps"
export PATH="$HOME/.local/bin:$PATH"
ply-deps version
```

Add `~/.local/bin` to `PATH` in your shell configuration to keep it available in
new terminals. The archive also contains `LICENSE`, `NOTICE` and `README.md`.

The macOS binary is unsigned. If macOS blocks it because it was downloaded from
the internet, and you trust the download after verifying its checksum, remove
quarantine from this binary and run it again:

```sh
xattr -d com.apple.quarantine "$HOME/.local/bin/ply-deps"
ply-deps version
```

Alternatively, build from source. This requires Rust/Cargo and a C compiler for
the Java parser:

```sh
cargo install --git https://github.com/plybuild/ply-deps --locked
```

Or install from a clone:

```sh
git clone https://github.com/plybuild/ply-deps
cd ply-deps
cargo install --path . --locked
```

Ensure Cargo's install directory (normally `~/.cargo/bin`) is on `PATH`.

## Run

```text
ply-deps measure [--limit N] [--workers N] <root> [<module>...]
ply-deps graph   [--workers N] <root> [<module>...]
ply-deps version
ply-deps help
```

`measure` writes `ply-deps/v1`: D, R, explanations and ranked lists. `graph`
writes `ply-deps-graph/v1`: the package graph, edges and source sites, without
list truncation. Both write one JSON object on one line to stdout.

With no modules, the whole root is measured. Module arguments select directories
under the root that contain a `pom.xml`; paths can be relative to the root.
Dependencies leaving that scope appear in `outside_scope_edges` and do not
contribute to its R. Module boundaries come from `pom.xml`, not Gradle files.

Flags go before the root. `--limit` applies only to `measure` (default 10,
range 1–1,000,000). `--workers` controls parallel reading and parsing (default
logical CPU count, capped at 256; range 1–256). The same input, scope, limit
and tool version give byte-identical output, including across worker counts.

Examples from the golden test trees, run from a clone:

```sh
ply-deps measure testdata/golden/01-reach-hand/tree
ply-deps measure --limit 1 --workers 2 testdata/golden/01-reach-hand/tree
ply-deps measure testdata/golden/03-split-use/tree m1
ply-deps graph --workers 2 testdata/golden/03-split-use/tree m1 m2
ply-deps measure testdata/golden/04-cycle-pair/tree
```

The first example reports D `697/121` (display `5.7`), R `67/121` (display
`55.4`, a percentage), `limited_by: "own"`, and `core` as the most expensive
package. The cycle example has a complete graph but no D: its code is below
the 10,000-line minimum.

## Read the result

Read status before the score:

| Field in `measure` | Meaning |
|---|---|
| `graph.status`, `graph.reasons` | `complete`, `partial` or `unavailable`, and why. In `graph` output these fields are at the top level. |
| `dependencies.status`, `dependencies.reasons` | `measured`, `not_applicable` (below 10,000 production code lines), or `unavailable`. Missing scores are `null`, not zero. |
| `dependencies.value`, `target_met` | D and whether its exact value is at least 9. |
| `dependencies.R`, `own`, `importers` | Total reach, its package-size term, and its term from direct and transitive importers. R = own + importers. |
| `dependencies.limited_by` | `own` if package size dominates, `importers` if importer reach dominates, `both` if equal, `none` at D = 10. Only set when D is measured. |
| `packages.items` | Packages ranked by `cost` descending. Compare `own_term` and `importers_term` to see why each is expensive. |
| `cycles.components.items` | Groups in which every package reaches every other. `mutual_pairs` lists direct two-way edges; `top_holders` and directional `holders` identify their files and source lines. Longer cycles need not have a mutual pair; inspect `graph` edges. |
| `dependencies.omitted`, `unresolved` | Missing files or unresolved references tolerated by the measurement. With `unresolved`, D is an upper bound. Inspect `files.unmeasured`, `graph.diagnostics` and `graph.split_packages` for evidence. |

Ratios have `exact` (a fraction string) and `display`. D's display is rounded
down to one decimal; reach and cost displays are percentages. Compare exact
fractions so a small change is not hidden by display rounding.

Ranked lists have `items`, `total` and `truncated`. Increase `--limit` when a
needed list is truncated; totals and scores already use the full data. Holder
line lists and unresolved-reference site lists are always capped at 20 in
`measure`; use `graph` for all source sites.

The model measures source dependencies, not runtime coupling. Files recognized
as generated are excluded: a leading comment containing `Code generated `
followed by `DO NOT EDIT`, or a top-level declaration annotated with
`@Generated`, `@javax.annotation.Generated`, or `@javax.annotation.processing.Generated`.
Paths containing `/src/test/` (including root-level `src/test/`)
are treated as tests. A `.kt` file found by the scan makes the graph unavailable,
even outside selected modules. Fully qualified names without
imports, inherited member names and Javadoc references are not measured.

| Exit | Meaning and action |
|---|---|
| 0 | Graph is complete. D may still be `not_applicable`; a low D does not fail the command. |
| 1 | JSON is usable, but the graph is partial or unavailable. Read reasons and omissions; D may still be measured. |
| 2 | Usage error. Stdout is empty; fix arguments using stderr and `ply-deps help`. |
| 3 | Run failed. Discard stdout, which may be incomplete, and inspect stderr. |

## Claude Code skill

Install the CLI first. Copy [skills/ply-deps/SKILL.md](skills/ply-deps/SKILL.md)
to `~/.claude/skills/ply-deps/SKILL.md` for personal use, or to
`.claude/skills/ply-deps/SKILL.md` in the project you want to analyze. These are
the standard Claude Code skill locations.
Ask Claude to use ply-deps to measure package dependencies or compare a change.
The skill guides status checks, interpretation, cycle investigation and before/after
measurement; installing the CLI alone does not install the skill.

## Development

```sh
cargo build --release
make check
```

The binary is `.build/target/release/ply-deps`. `make check` runs formatting,
lint and tests, including byte-for-byte golden outputs and worker determinism.
The Java fixtures and expected JSON are in `testdata/golden/`.

## Contributing

Issues are welcome; pull requests by agreement.

## License

Apache-2.0, see [LICENSE](LICENSE) and [NOTICE](NOTICE).
