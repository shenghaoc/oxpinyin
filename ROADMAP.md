# Roadmap

The [source policy](docs/source-policy.md#stages) defines what each stage permits.

## Reference pin

The pin is libpinyin 2.11.92 at `074a2219`.
[`tools/oracle/oracle-pin.txt`](tools/oracle/oracle-pin.txt) is authoritative.
The reference cell is tkrzw on both sides.
The [pinned-behaviour page](docs/pinned-behaviour.md) defines the build and the behaviour target.

## Stage 1: complete

The candidate surface agrees bit-identically with the pin-built oracle on every corpus input.
The drop-in library passes all 1,571 corpus rows and exports all 79 `pinyin_*` symbols.
The sentence-trellis residual is a frozen exception (compatibility policy row 11).

## Stage 2: current

Stage 2 replaces how existing required work is represented or performed, in idiomatic Rust, without adding a capability.

### Exit gate: the third bug-for-bug sweep

The sweep has checked every divergence-register entry against the pin's source, with the round-2 audit items carried to round 3 (#573).
Its corrections are in the [register](docs/findings/upstream-divergences.md).
Language artefacts are recorded under the [internal-language-artefact rule](docs/findings/compatibility-policy.md#internal-language-artefacts) and are not reproduced.

One part remains: every differential on all three cells.
The [release coverage](docs/runbooks/verification.md#3-sweep-and-release-coverage) of 0.1.0 is that run.

### Open items in the algorithm record

The [algorithm record](docs/README.md#design) has no open item.

### Internal implementation

oxpinyin code may replace how existing required work is represented or performed.
It adds no unapproved capability, independently maintained parallel product model or observable behaviour; the compatibility policy governs permitted differences.
Code is removed when it is unused, redundant, introduces an unapproved behavioural difference or capability, or retains complexity whose costs are not justified, along with tests that exist only to exercise the removed behaviour.
Optional retained complexity, such as a cache, must justify itself in memory, execution time or binary size ([source policy](docs/source-policy.md#internal-implementation-and-performance)).
Existing registered exceptions remain in force until each is revisited on its own.
Each change lands independently and does not block the sweep.

## Stage 3: after Stage 2

Nothing has landed.
The [source policy](docs/source-policy.md#stage-3) states when Stage 3 starts and what a departure requires.
Each candidate adds one opt-in cargo feature:

1. Compile the text model during data preparation.
   This changes the system data files.
2. Move the system bigram from the backend's `bigram.db` into a compiled blob.
   This changes the system data files.
3. Upgrade the model: trigram or Kneser-Ney smoothing, typo edges, or oxpinyin's own data.
   This changes output.
4. Dictionary cursor walks for lattice building.
   This changes how dictionary searches are performed.
5. Incremental lattices for each keystroke.
   This retains work between guesses instead of rebuilding it.
6. Per-session arenas.
   This adds allocation and retention work that the pin does not do.
