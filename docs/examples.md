# Dependency problems, measured before and after

These small Java trees show how to read a `ply-deps measure` report and choose
an edit. Each before/after result below comes from running the release build
used in [the ThingsBoard measurement](performance.md). The Java shown here is
the complete input, not an extract from a larger application.

R is the weighted average of package reach. A package reaches itself and every
package that depends on it, including through intermediate packages. Its `cost`
is `share × reach`; adding package costs gives R. The `own` term measures the
effect of package size; `importers` adds the effect of dependent packages.
A dependency arrow below means “imports”.

All these small runs report `graph.status: "complete"`. Their D score is absent:
`dependencies.status: "not_applicable"`, `reasons: ["below_minimum_size"]`, and
`value: null`. The reported `model.minimum_code_lines` is 10,000. R is still
available. Do not turn these small examples into invented D scores; a real D
measurement appears at the end.

## Reproduce the small trees

From a ply-deps checkout, build with `cargo build --release --locked`. Put the
files below under `.build/examples/<case>/before/src/main/java/`, with package
names as directories. Make the described edits in a separate `after` tree.
Use `cycle`, `hub`, and `oversized` as the case names. No Maven file is needed;
the report identifies the root module as `.`.

Keep the line breaks shown: code lines, including package declarations, imports
and braces, are the weights. The tables show actual JSON field paths; ratio
cells contain `exact` followed by `display` as a percentage.

```sh
mkdir -p .build/evidence
for case in cycle hub oversized; do
  for phase in before after; do
    .build/target/release/ply-deps measure ".build/examples/$case/$phase" \
      > ".build/evidence/$case-$phase.json"
  done
done
```

## A cycle between orders and invoices

Before: `orders → invoices → orders`.

`orders/Order.java`:

```java
package orders;
import invoices.Invoice;
public class Order {
    public Invoice invoice;
}
```

`invoices/Invoice.java`:

```java
package invoices;
import orders.Order;
public class Invoice {
    public Order order;
}
```

The report identifies the cycle in `cycles.components.items`: its package IDs
are `1:.:invoices` and `1:.:orders`. Its `mutual_pairs.items` identifies both
directions; each direction's `holders.items` points to the importing file and
`lines.items: [2]`. These are the imports to inspect.

Assume an invoice only needs an order reference, not the complete order object.
Replace `invoices/Invoice.java` with:

```java
package invoices;
public class Invoice {
    public String orderReference;
}
```

`Order.java` stays as shown. The resulting direction is `orders → invoices`.
In a real application, callers must supply that reference instead of the object.

| Report field | Before | After |
|---|---:|---:|
| `dependencies.context.T` | 10 | 9 |
| `dependencies.context.packages` | 2 | 2 |
| `dependencies.context.production_edges` | 2 | 1 |
| `cycles.components.total` | 1 | 0 |
| `dependencies.R` | `1/1` · 100.0% | `61/81` · 75.3% |
| `dependencies.own` | `1/2` · 50.0% | `41/81` · 50.6% |
| `dependencies.importers` | `1/2` · 50.0% | `20/81` · 24.7% |

Before, each package reaches the whole tree. After, `invoices` still reaches
100.0% because `orders` imports it, but `orders` reaches only itself:
`packages.items` for `orders` has `reach.exact: "5/9"`, display `55.6`.
Breaking the reverse dependency reduces importer reach. Removing the import
also changes the line weights, which is included in the measured R.
D remains `not_applicable` on both sides.

## A central package with many importers

Before, unrelated value types share `common`. Each consumer imports only the
type it needs, but the graph sees dependencies on the whole package.

Create a file for every row in these tables. Replace the uppercase placeholders
in the templates with the exact names in the row, preserving the line breaks.

| File | TYPE |
|---|---|
| `common/Price.java` | `Price` |
| `common/Address.java` | `Address` |
| `common/Label.java` | `Label` |
| `common/Stock.java` | `Stock` |

```java
package common;
public class TYPE {
    public String value;
}
```

| File | PACKAGE | CLASS | TYPE |
|---|---|---|---|
| `checkout/Checkout.java` | `checkout` | `Checkout` | `Price` |
| `delivery/Delivery.java` | `delivery` | `Delivery` | `Address` |
| `catalog/Catalog.java` | `catalog` | `Catalog` | `Label` |
| `inventory/Inventory.java` | `inventory` | `Inventory` | `Stock` |

```java
package PACKAGE;
import common.TYPE;
public class CLASS {
    public TYPE value;
}
```

The `packages.items` row for `common` reports `weight: 16`, `ca: 4`,
`transitive_importers: 4` and `importer_weight: 20`. Its `reach` is `1/1`
(100.0%), and its `cost` is `4/9` (44.4%). Within that cost, `own_term` is
`16/81` (19.8%) and `importers_term` is `20/81` (24.7%). The latter exposes
the cost of the consumers depending on this central package. There is no cycle.

Separate the independent concepts into packages, move their files, change their
package declarations, and update the consumer imports:

| Move | Updated import in consumer |
|---|---|
| `common/Price.java` → `pricing/Price.java` | `import pricing.Price;` |
| `common/Address.java` → `address/Address.java` | `import address.Address;` |
| `common/Label.java` → `labels/Label.java` | `import labels.Label;` |
| `common/Stock.java` → `stock/Stock.java` | `import stock.Stock;` |

The class bodies stay the same. The directions are now `checkout → pricing`,
`delivery → address`, `catalog → labels`, and `inventory → stock`.

| Report field | Before | After |
|---|---:|---:|
| `dependencies.context.T` | 36 | 36 |
| `dependencies.context.packages` | 5 | 8 |
| `dependencies.context.production_edges` | 4 | 4 |
| `cycles.components.total` | 0 | 0 |
| `dependencies.R` | `169/324` · 52.2% | `61/324` · 18.8% |
| `dependencies.own` | `89/324` · 27.5% | `41/324` · 12.7% |
| `dependencies.importers` | `20/81` · 24.7% | `5/81` · 6.2% |

After, each value package has `transitive_importers: 1`, `reach: 1/4`
(25.0%) and `cost: 1/36` (2.8%). The number of edges did not change; each
edge now reaches a smaller, relevant package. Both the size and importer terms
fall. D remains `not_applicable` on both sides.

A central package is not automatically wrong. Split it when its responsibilities
are independent, as they are here; keep a cohesive shared contract together.

## An oversized package, even without importers

Use the same `common/Price.java`, `common/Address.java` and `common/Label.java`
from the value-type template above, plus `audit/Audit.java` below. There are no
consumer classes and no `Stock.java` in this example.

```java
package audit;
public class Audit {
}
```

The `common` row reports `weight: 12`, `share: 4/5` (80.0%),
`transitive_importers: 0`, and `importers_term: 0/1` (0.0%). Its
`own_term` and `cost` are both `16/25` (64.0%). This is an oversized package
relative to this tree: it dominates R through size alone. No cycle or central
importer pattern is needed, and ply-deps does not emit an “oversized” verdict.
The evidence is the ranked row and its terms.

Move the independent types to `pricing/Price.java`, `address/Address.java`
and `labels/Label.java`, updating the package declarations as in the hub fix.
Keep `Audit.java` unchanged. None of these classes requires another package.

| Report field | Before | After |
|---|---:|---:|
| `dependencies.context.T` | 15 | 15 |
| `dependencies.context.packages` | 2 | 4 |
| `dependencies.context.production_edges` | 0 | 0 |
| `cycles.components.total` | 0 | 0 |
| `dependencies.R` | `17/25` · 68.0% | `19/75` · 25.3% |
| `dependencies.own` | `17/25` · 68.0% | `19/75` · 25.3% |
| `dependencies.importers` | `0/1` · 0.0% | `0/1` · 0.0% |

Only the size term falls. D remains `not_applicable` on both sides. This fix
works because the responsibilities can actually be separated; moving tightly
coupled classes into packages that all depend on each other would retain their
reach through the resulting cycles.

## A real score: ThingsBoard

The same build measured the complete ThingsBoard tree identified in
[performance.md](performance.md). These are selected fields from that run:

```json
{
  "status": "measured",
  "value": {"exact": "368901069643/48914974443", "display": "7.5"},
  "target_met": false,
  "limited_by": "importers",
  "R": {"exact": "6305426006/16304991481", "display": "38.7"},
  "own": {"exact": "1406726863/146744923329", "display": "1.0"},
  "importers": {"exact": "55342107191/146744923329", "display": "37.7"},
  "context": {
    "universe": "jvm_production",
    "packages": 883,
    "production_edges": 8597,
    "T": 383073
  }
}
```

These fields are under `dependencies`. Unlike the small examples, this tree
exceeds the reported minimum, so `value` contains D. The report's
`model.target` is `9/1`: D displayed as 7.5 does not meet it. Importer reach
dominates the score; package size alone contributes little. This directs an
agent toward the highest-cost package rows and their importers, then the cycle
holders, to find a concrete dependency to change.

Lower R raises D until the scale's ceiling, but the benefit of an actual edit
must be measured in the same full scope. No ThingsBoard fix is claimed here.
The report marks the model `experimental: true` and `calibrated: false`;
use the score with its dependency evidence. See the [README](../README.md#read-the-result)
for status handling and the limits of source dependency analysis.
