# Documentation

This index lists every document under `docs/` with its status.
New results go in pull request bodies ([verification reporting rules](runbooks/verification.md#7-proportionate-verification)); git history holds every retired document.

Statuses:

- **policy** or **contract**: normative. A change needs maintainer approval ([approval conditions](../CONTRIBUTING.md#approval-conditions)).
- **register**: a living list. The [divergence register](findings/upstream-divergences.md) holds one entry per difference from the pin.
- **reference**: describes the pin or the tree within the scope that the document states.
- **procedure**: the steps of a manual task.
- **machine-read**: a flag beside a status. A program or test reads the document or names its path, so the path and the parts it reads stay unchanged.

## Project

| Document | Subject | Status |
| --- | --- | --- |
| [`constitution`](constitution.md) | Project rules and the supported external interfaces | policy |
| [`pinned-behaviour`](pinned-behaviour.md) | The product, the pin, drop-in identity, permitted differences and Stage 3 | policy |
| [`source-policy`](source-policy.md) | How behaviour is derived from source; stage rules | policy |
| [`architecture`](architecture.md) | Crates, module layering, unsafe code, backends, dependencies, threat model | reference |
| [`rust-conventions`](rust-conventions.md) | Rust code rules | policy |
| [`packaging`](packaging.md) | cargo-c, the installed tree, releases and release artifacts | reference |
| [`performance`](performance.md) | Measured resource use | reference |

## Design

| Document | Subject | Status |
| --- | --- | --- |
| [`design/input`](design/input.md) | Keys, the syllable inventory, the parsers, the segment graph, the key matrix, option bits | reference |
| [`design/dictionary`](design/dictionary.md) | System file formats, the store seam and backends, the language model, the user store, the save cycle | reference |
| [`design/conversion`](design/conversion.md) | Scoring, the n-best decoder, constraints, phrase segmentation, candidate construction, prediction | reference |
| [`design/editor`](design/editor.md) | `Flavor`, `Context`, `Instance`, `Session`, the candidate list, errors, the trait seam, the C glue | reference |
| [`design/tools`](design/tools.md) | The training pipeline, segmenters, K-mixture model, table generators, the interpolation text | reference |

## Findings

| Document | Subject | Status |
| --- | --- | --- |
| [`compatibility-policy`](findings/compatibility-policy.md) | Where oxpinyin may differ from the pin, and where it may not | policy |
| [`upstream-divergences`](findings/upstream-divergences.md) | Every difference from the pin, and the pin aborts that oxpinyin reproduces | register |
| [`upstream-defects`](findings/upstream-defects.md) | Pin defects to report upstream | register |
| [`abi-allocator-pairing`](findings/abi-allocator-pairing.md) | The allocator-pairing registers, the gate and caller-owned strings | contract (the two `.alloc` registers) |
| [`external-io-boundary`](findings/external-io-boundary.md) | The external I/O boundary | policy |
| [`glib-libc-inventory`](findings/glib-libc-inventory.md) | GLib and libc calls at the pin and their counterparts | reference |
| [`installed-naming`](findings/installed-naming.md) | The installed tree takes libpinyin's name; the source tree keeps ours | reference |
| [`model-provenance`](findings/model-provenance.md) | Model and table provenance | policy (model20 not redistributable) |
| [`sentence-surface`](findings/sentence-surface.md) | The sentence-selection residuals | reference, machine-read |
| [`tkrzw-distro-compat`](findings/tkrzw-distro-compat.md) | Debian ships libpinyin on tkrzw; Ubuntu's tkrzw corrupts records | reference, machine-read |

## Testing

| Document | Subject | Status |
| --- | --- | --- |
| [`testing/README`](testing/README.md) | Test placement, inputs, C-boundary expectations, utility cases, frozen captures, session replay | policy |
| [`testing/fixture-adapters`](testing/fixture-adapters.md) | The fixture data seam | reference |
| [`testing/upstream-test-coverage`](testing/upstream-test-coverage.md) | Upstream test coverage ledger and fuzz harnesses | register |

## Runbooks

| Runbook | Use it to | Status |
| --- | --- | --- |
| [`setup`](runbooks/setup.md) | set up native development on Linux, macOS or Windows, and run the contribution checks | procedure |
| [`verification`](runbooks/verification.md) | select the cells, local checks and CI merge conditions for a change | policy |
| [`backends`](runbooks/backends.md) | build and test under a store backend other than the default | procedure |
| [`oracle`](runbooks/oracle.md) | build the pin and run the differentials against it | procedure |
| [`pin-captures`](runbooks/pin-captures.md) | stage the pin's observations of the apostrophe inputs for review | procedure |
| [`cloud`](runbooks/cloud.md) | provision a remote Linux host so that every gate runs there | procedure |
| [`benches`](runbooks/benches.md) | run a Callgrind or Massif recipe, or a plain timing | procedure |
| [`goldens-and-pins`](runbooks/goldens-and-pins.md) | refresh a golden, move the oracle pin, or freeze a pinned number again | procedure |
