# Pinned behaviour

oxpinyin is a GPL-3.0-or-later idiomatic Rust rewrite of libpinyin 2.11.92.
On Linux it ships as a drop-in replacement at the `libpinyin.so.15` ABI, and the Zhuyin facade as `libzhuyin.so.15`.
Project claims call it an "idiomatic Rust rewrite"; they do not claim that it succeeds libpinyin, and performance comparisons are stated only as scoped measurements ([controlling rule](source-policy.md#controlling-rule)).

The goal: on Linux, the shipped object cannot be told apart from libpinyin's shared object, except for the established exceptions.
It has the same SONAME, exports, data, user files and behaviour, measured against the pin.
Other programs use its C ABI as they use libpinyin. That ABI is the product.

This page states the target: the pin's behaviour, including defects.
The [compatibility policy](findings/compatibility-policy.md) defines the permitted differences, and the [roadmap](../ROADMAP.md) the current status.

## The pin

The pin is libpinyin 2.11.92 at `074a2219`; `tools/oracle/oracle-pin.txt` is authoritative.
The reference build is the pin's autoconf build with `--with-dbm=Tkrzw`, the default of `tools/oracle/build.py`; `--dbm` selects another backend.
A bare `./configure` selects Berkeley DB (`configure.ac:94`), which is libpinyin's default, not the reference build's.
`build.py` uses autoconf's default `-g -O2` without `-DNDEBUG`, so every assertion at the pin is active.

## Identity

- The SONAME is `libpinyin.so.15`, from libtool `-version-info 15:0`, and `libzhuyin.so.15` for the `--enable-libzhuyin` facade.
- Headers install under `include/libpinyin-<pin version>/`. `libpinyin.pc` keeps the fields `pkgdatadir`, `database_format` and `exec_prefix`. The version follows the pin (`libpinyin_tag`).
- Every export of the pin is kept ([ABI scope](findings/compatibility-policy.md#scope)).

[Drop-in identity](packaging.md#drop-in-identity) states what `dlopen("libpinyin.so.15")` requires of the installed library.

## Behaviour

For every exported symbol, oxpinyin gives the pin's result for the same inputs and state:

- return status, out-parameters and the data they point to;
- written lengths and handle-state transitions;
- written files and stderr bytes;
- process-wide side effects.

State includes the on-disk user state of a same-backend user directory.
On Linux, the library and tools use the pin's external input and output calls ([external I/O](findings/compatibility-policy.md#external-io)); a Rust equivalent needs source proof for every input.
The utilities keep the pin's binary names, options, help, messages, inputs and outputs. K-mixture working files are backend DBMs. The `scripts2/` Python build generators are outside the tool scope.
The `errno` that a successful call leaves is not compared unless the API gives it meaning.

## Storage

oxpinyin supports the pin's three backends ([backend selection](architecture.md#backend-selection)) and handles the selected backend's files natively and identically:

- **System data:** the directory that `pinyin_init` opens. It holds backend DBMs, `MemoryChunk` library files and `table.conf`, which decides the libraries and their names, including valid non-stock configurations.
- **User data:** `user.conf`, `user_bigram`, the user indexes, `user.bin` and the `*.dbin` logs. Builds on the same backend use the same user directory. Opening the directory with a different backend wipes the nonconforming profile files in place; neither libpinyin nor oxpinyin built with tkrzw reads Berkeley DB user files.

The [dictionary design](design/dictionary.md) describes the formats.

## Pin defects

oxpinyin reproduces observable pin defects and records them as [upstream defects](findings/upstream-defects.md) instead of fixing them. Examples:

- `pinyin_init` and `zhuyin_init` leave the process `LC_NUMERIC` at `"C"`.
- On Linux, the `mmap … failed!` and `open … failed!` writers give the pin's stderr bytes where the registered dispositions require them.
- Behaviour on defective dependency builds is reproduced, including the tkrzw LTO sentinel.
- Predicted-candidate ranking and training follow rules derived from the pin's source.

An undefined read follows its class (b) entry in the [divergence register](findings/upstream-divergences.md).
Where the pin aborts, oxpinyin aborts with `std::process::abort()` ([failure behaviour](findings/compatibility-policy.md#failure-behaviour)).

## Permitted differences

Every observable difference outside the established exceptions is a defect to revert.
The policy's [decision order](findings/compatibility-policy.md#decision-order) decides each one, under its [exception class](findings/compatibility-policy.md#exception-classes), a [standing ruling](findings/compatibility-policy.md#standing-maintainer-rulings) or its own [register](findings/upstream-divergences.md) entry. None is admitted by analogy.

Internal structure is free within the [constitution](constitution.md) and the [source policy](source-policy.md):

- Rust interfaces are internal ([interface ruling](constitution.md#external-interfaces)). A signature change updates every in-tree caller in the same change.
- oxpinyin reduces libpinyin's tight coupling while it keeps the behaviour. The aim is fewer unnecessary dependencies between modules, not fewer crates.
- A concrete type passes through its consumers. Type erasure is used only for runtime heterogeneity, a standard or foreign interface, or a measured trade-off.
- An implementation can be faster or smaller than the pin by any amount; the [performance standard](source-policy.md#performance-standard) governs added complexity.
- The [Rust conventions](rust-conventions.md) set the lints. Lints do not prove that behaviour corresponds.

## Stage 3

A Stage 3 departure adds an unapproved capability or a parallel product model, or changes observable output, files or the ABI beyond what the compatibility policy permits: for example a new language model, different candidate behaviour or an incompatible data format.
The [source policy](source-policy.md#stage-3) states what a departure requires: an opt-in cargo feature, off by default, a default build that stays bug-for-bug compatible, and no claim of libpinyin's binary identity for a build that breaks the ABI or data formats.
See the [Stage 3 roadmap](../ROADMAP.md#stage-3-after-stage-2).

## Deriving behaviour

Behaviour comes from the pin's source first, and from the disassembly of the pin-built object when the source does not settle the question ([source policy](source-policy.md#stage-2)).
The reference cell is the default; backend-specific code uses its backend, and Zhuyin uses `libzhuyin.so.15`.

No frontend in this repository drives the ABI end to end; fcitx5-oxpinyin is a reference consumer.
The [libpinyin wiki](https://github.com/libpinyin/libpinyin/wiki) and the [ibus-libpinyin wiki](https://github.com/libpinyin/ibus-libpinyin/wiki) describe the upstream projects; the pinned source is the authority where they differ.
