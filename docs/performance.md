# Measuring ThingsBoard in under a second

ply-deps measured **383,073 production code lines** in ThingsBoard in a median
**0.49 seconds** on an **Apple M4 Max**. All **12 timed runs** finished in
**0.47–0.51 seconds**, with maximum resident memory of **155.75 MiB**.
These are warm-filesystem-cache measurements of the whole `measure` command,
including source discovery, parsing, graph analysis and JSON output.

## Input and machine

| Item | Measured configuration |
|---|---|
| ThingsBoard revision | `d39bcf650ed7aefd84267b7ec452b743cb7a3def` |
| Input | Full Git archive of that revision; no module arguments |
| ply-deps | `1.0.0` |
| Build | `cargo build --release --locked` |
| Machine | Apple M4 Max, 16 cores, 48 GB unified memory |
| Operating system | macOS 15.3.1, build 24D70 |
| Workers | Default: 16 on this machine; no `--workers` flag |
| Output limit | Default; no `--limit` flag |
| Measurement time | 2026-12-05, starting after the load sample at 22:48:03 UTC |

The ThingsBoard checkout was read only. `git archive` exported the pinned
revision into this worktree's `.build/thingsboard`; no checkout switch or build
of ThingsBoard was involved. Only the exported files were measured.

Immediately before the warm-up and timed runs, the machine reported:

| Load | Value |
|---|---:|
| Load average (1m / 5m / 15m) | 5.56 / 4.94 / 5.05 |
| Share of 16 cores (1m / 5m / 15m) | 34.8% / 30.9% / 31.6% |
| Memory pressure | normal |
| Swap used | 0 |

This was a lightly loaded shared machine, not an otherwise idle benchmark host.
The release build and archive export finished before timing. A full untimed
`measure` invocation warmed the filesystem cache; then the timed processes ran
serially. No cache purge was performed. Each invocation reparsed the source.

## Results

Every timed invocation exited successfully and reported the same measurement:

| Report field | Value |
|---|---:|
| `graph.status` | `complete` |
| `graph.observed.code_lines` / `dependencies.context.T` | 383,073 |
| `graph.observed.packages` | 883 |
| `graph.observed.modules` | 69 |
| `graph.observed.production_edges` | 8,597 |
| `files.production` | 5,524 |
| `files.test` | 1,471 |
| `files.unmeasured.total` | 0 |
| `dependencies.status` | `measured` |
| `dependencies.R.display` | 38.7% |
| `dependencies.value.display` | 7.5 |

The line count is ply-deps' production-code weight, not all physical lines in
the repository. Test files are read but test edges do not contribute to R.
Packages are module/package nodes, so a package name shared across modules can
produce separate nodes. The graph reports `split_package_resolved`; its sole
unresolved import is in test code and does not make the production graph partial.

macOS `/usr/bin/time -lp` reported these wall times and peak resident set sizes:

| Run | Wall seconds | Maximum RSS, bytes |
|---|---:|---:|
| 01 | 0.50 | 158482432 |
| 02 | 0.48 | 155172864 |
| 03 | 0.51 | 155500544 |
| 04 | 0.49 | 154796032 |
| 05 | 0.49 | 153567232 |
| 06 | 0.50 | 160235520 |
| 07 | 0.48 | 161824768 |
| 08 | 0.47 | 158941184 |
| 09 | 0.48 | 158253056 |
| 10 | 0.48 | 163315712 |
| 11 | 0.49 | 155729920 |
| 12 | 0.51 | 154124288 |

Median wall time: **0.49 s**. Minimum: **0.47 s**. Maximum: **0.51 s**.
Maximum RSS across the runs: **163,315,712 bytes (155.75 MiB)**.
The timer reports wall time to hundredths of a second; these figures do not
claim finer timing precision. RSS is the peak for a process, not total allocated
memory or the operating system's filesystem cache.

## Repeat the measurement

Run from a ply-deps checkout with Cargo and its compiler on `PATH`. Use a local
ThingsBoard Git repository containing the pinned commit, and set
`thingsboard_repo` to its absolute path. The export directory must be new or
empty, so an earlier export cannot leave unrelated files in the measurement.

```sh
set -eu
# Set this to your local ThingsBoard Git checkout.
thingsboard_repo=/absolute/path/to/thingsboard

mkdir -p .build/tmp .build/evidence/performance
export TMPDIR="$PWD/.build/tmp"
cargo build --release --locked
mkdir .build/thingsboard
set -o pipefail
git -C "$thingsboard_repo" archive d39bcf650ed7aefd84267b7ec452b743cb7a3def \
  | tar -xf - -C .build/thingsboard

# Record load and run when it is low, with normal memory pressure.
uptime | tee .build/evidence/load-before.txt

# One untimed warm-up, then twelve separate serial processes.
.build/target/release/ply-deps measure .build/thingsboard \
  > .build/evidence/performance/warmup.json
for run in 01 02 03 04 05 06 07 08 09 10 11 12; do
  /usr/bin/time -lp -o ".build/evidence/performance/run-$run.time" \
    .build/target/release/ply-deps measure .build/thingsboard \
    > ".build/evidence/performance/run-$run.json" || exit $?
done
```

The timed command is exactly
`.build/target/release/ply-deps measure .build/thingsboard`, with stdout written
to the run's JSON file. The archive, build and warm-up are outside the timing.
The timer flags and RSS units above are for macOS.

Summarize the saved timer output with Python:

```sh
python3 - <<'PY'
from pathlib import Path
import re
import statistics

runs = sorted(Path('.build/evidence/performance').glob('run-*.time'))
walls, rss = [], []
for run in runs:
    text = run.read_text()
    walls.append(float(re.search(r'^real\s+(\S+)', text, re.M)[1]))
    rss.append(int(re.search(r'(\d+)\s+maximum resident set size', text)[1]))
print('runs:', len(runs))
print('wall seconds: median', statistics.median(walls),
      'min', min(walls), 'max', max(walls))
print('max RSS bytes:', max(rss), 'MiB:', max(rss) / 1048576)
PY
```

Inspect each JSON report's status and measured scope alongside the timing.
The public input is [ThingsBoard at the pinned revision](https://github.com/thingsboard/thingsboard/tree/d39bcf650ed7aefd84267b7ec452b743cb7a3def).
The “about 380,000 lines in under a second” claim describes this input, hardware,
load and cache state; it is not a cold-cache result or a guarantee for every tree.

## Why this workload is fast

ply-deps parses Java files in parallel across CPU cores with tree-sitter. Each
worker reuses its parser, extracts dependency facts, and releases the source
text and syntax tree instead of keeping all trees in memory. It analyzes source
directly, without compiling the Java application or resolving its build artifacts.

The process has no tracing garbage collector, so there are no garbage-collection
pauses. Retaining compact facts and the package graph keeps the observed memory
footprint low: at most 155.75 MiB in these runs. Parallel parsing, bounded parser
state and a warm filesystem cache help explain the result. These runs measure
the whole command; they do not isolate the speedup due to any individual choice.

See [the examples](examples.md) for how reach changes after concrete dependency
fixes, and the [README](../README.md) for what ply-deps measures.
