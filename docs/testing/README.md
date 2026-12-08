# Testing

This page describes where tests belong, what their expected values rest on, and the frozen inputs.
The [oracle runbook](../runbooks/oracle.md) builds the pin, [goldens and pins](../runbooks/goldens-and-pins.md) refreshes frozen values, and the [verification procedure](../runbooks/verification.md) selects the checks for a change.

| Document | Subject |
| --- | --- |
| [`fixture-adapters`](fixture-adapters.md) | The fixture data seam |
| [`upstream-test-coverage`](upstream-test-coverage.md) | Upstream test coverage ledger and fuzz harnesses |

## Where tests belong

oxpinyin has two kinds of test.

A module test checks the behaviour and invariants of its own crate, normally through the crate's production entries.
It lives in the module's sibling `tests.rs`, declared as `#[cfg(test)] mod tests;`, and may use private items.
A test-only file that the tests of several modules share is a child of the owning module's `tests.rs`: it lives under `tests/`, is declared in `tests.rs`, and is named `crate::…::tests::<file>`.
The library's archive leaves out only `tests.rs` and `tests/`, so a test-only file with another name would ship in the `.crate`.
It calls a private helper directly only when the production entry cannot reach the case, reaches it only at a high cost, or when it compares retained speed code with its plain path.
The Pinyin C crate tests its output allocations in `ffi/tests.rs` with the production helpers and their matching deallocators.
A separate test target stays only where a compilation boundary is needed.

A verification test checks behaviour at an interface that a consumer uses: an exported C function of `oxpinyin-capi` or `oxzhuyin-capi`, or the arguments, standard streams, exit status and files of a utility or the REPL.
It lives in the crate's one test target, `tests/it/main.rs`, with one module for each topic.
A helper that more than one topic uses lives in `tests/it/support.rs`. An abort test names itself by its full path.

On Linux, `just abi` compiles a C++ consumer for each public header and links it against its shared library. It also runs the Rust test in `tools/abi`, which loads both libraries and checks allocation ownership under AddressSanitizer with leak detection.

A test helper has one definition.
In each C crate, `src/test_support.rs` and `tests/it/support.rs` include the same files by `#[path]`: `src/test_support/abi.rs` for that crate's helpers, and `tests/support/c_harness.rs` and `tests/support/native_fixture.rs` for the helpers that both C crates use.
A test build binds the crate's own name with `extern crate self`, so a shared file names the exported functions the same way in both targets.

A behaviour is tested where it is implemented. A higher crate tests only the decisions and connections that it adds.
A test exists for a failure mechanism that no other test protects; failure ordering and persisted file state are mechanisms too.
Different inputs or layers alone do not justify a test, and neither does a sibling entry point alone (another utility, REPL mode, parser scheme or C facade); its own dispatch, conversion, error propagation or observable effects do.
A test is redundant only when another test's assertions protect the same required behaviour.
One death test covers a shared abort path when the decisions that trigger it and the effects visible before it are checked elsewhere; a route whose abort is the only witness of its effects keeps its own.

Every expected result has a basis: a frozen pin observation, cited pin lines, a row of the divergence register, or a stated Rust contract.
Tests prefer real input and environmental failures.
A minimal non-shipping seam stays only where it is the sole adequate witness of a distinct production failure mechanism. No test bypasses an internal invariant to make a state that production cannot reach; specified handling of malformed external input stays testable.
The REPL has one session per mode, plus tests of the decisions it makes itself.
Only `oxpinyin` has a doc test: the `no_run` example of its crate documentation, which compiles but does not run because a doc test has no system data. nextest does not run doc tests; the Linux `rust` job of CI runs `cargo test --doc -p oxpinyin`. The development tools under `tools/` have no automated test suite, except `tools/abi`.

## Test inputs

Tests never skip and are never `#[ignore]`d.
Their inputs come from committed fixtures or the pinned `libpinyin-data` package; `just fetch-contract-data` supplies the package. A missing input is a test failure.
Pin behaviour comes from frozen observations, never from a live pin run.
A new regression uses reduced input and explains any substantial fixture or runtime cost. It extends existing cases where that keeps the test clear.

`just test --locked` runs the workspace tests through nextest. The read-fault and locale tests need its separate process for each test.

## C-boundary expectations

The frozen expectations of the C boundary live beside the modules that implement them, in the library. The C crates keep their conversion, dispatch and publication checks in their sibling `tests.rs` files and `tests/it` targets.
The expected values are inline in each test.
The two C crates' `testdata/pin-profiles.txt` files hold the pin-written profiles that the `pinned_profiles` tests of `src/dictionary/user/persistence` read.
An expectation changes at a pin bump under [the oracle pin](../runbooks/goldens-and-pins.md#3-the-oracle-pin).

The handoff tests cover a pin-written file that oxpinyin reads.
The reverse direction needs the pin, so it is the local command `just reverse-cross-open`, run after a change to a persistence writer, to serialisation or to a database format. `PREFIX` is the oracle prefix that `just provision-oracle` built, and the two subject libraries use the cell's backend:

```sh
cargo build -p oxpinyin-capi -p oxzhuyin-capi
just reverse-cross-open --cell tkrzw --pin-prefix PREFIX \
  --data "$(just fetch-contract-data)" \
  target/debug/liboxpinyin_capi.so target/debug/liboxzhuyin_capi.so

cargo build -p oxpinyin-capi -p oxzhuyin-capi --no-default-features --features bdb
just reverse-cross-open --cell bdb --pin-prefix PREFIX \
  --data PREFIX/lib/libpinyin/data \
  target/debug/liboxpinyin_capi.so target/debug/liboxzhuyin_capi.so
```

In each case oxpinyin writes a profile in a fresh worker, the case copies it, and the pin reads the copy and saves it again. The case checks the stored rows.
The tkrzw cell runs four cases: `issue1114-collision-load-save` (which also checks the saved bytes outside the timestamp, and reads tkrzw HashDBM bytes) and `save-929-logical-cross-open`, each for pinyin and zhuyin. The bdb and kc cells run the two `save-929-logical-cross-open` cases.
The command stops at the first failed case.
The Berkeley DB fixture writer and reader use `db5.3_load` and `db5.3_dump` from `PATH`; the writer clears `DB_HOME` and runs in an empty temporary directory.

## Utility compatibility cases

The frozen cases of the pin's utilities are Rust integration tests in `utils/tests/it/`, with the pin's results written as Rust values.
A run never captures the pin, reads a file of expected results or writes an expected value.
They need neither the pin nor downloaded model data; they reuse `fixtures/w3/<backend>`.
The frozen cases run on Unix; the portable utility tests also run on Windows.

```sh
cargo nextest run --locked -p oxpinyin-utils
cargo nextest list --locked -p oxpinyin-utils
```

| Suite | Utilities |
|---|---|
| `segmentation` | `ngseg`, `spseg`, `mergeseq` |
| `kmm_tools` | The seven K-mixture-model tools |
| `training` | N-gram and unigram generation, interpolation estimation and correction evaluation |
| `storage_tools` | Binary-file generation and interpolation import and export |
| `oxpinyin-repl` / `interactive` | The [interactive modes](upstream-test-coverage.md#interactive-modes), with product outputs and saved-file witnesses |
| `gen_pinyin_table`, `gen_zhuyin_table` | The table generators |
| `k_mixture_model_to_interpolation` | The interpolation converter |

Each original case ID is one test, named by the ID with hyphens replaced by underscores. Cases of one shape are `#[case::<name>]` arguments of one `#[rstest]` function (`frozen::<utility>::captured_cases::case_<number>_<name>`); the four save-refusal scenarios are plain `#[test]` functions.
Each case declares its arguments, stdin, input bytes or shared fixture, and its expected `Run`. Its comments give the original ID, the pin source citation, any register entry and any platform exception.
Shared setup uses `#[fixture]` and `assert_fs`; commands use `assert_cmd::cargo::cargo_bin_cmd!` with a 300-second timeout. There is no invocation interpreter, custom runner or update mode.

`tests/it/support/expected.rs` defines `Run` and `check`:

- `status` is `Exit(code)` or `Signal(number)`.
- `stdout` is `Exact(bytes)`, or `GlibOption(text)` for GLib help, which also accepts the `[OPTION…]` and `[OPTION...]` spellings of other GLib versions.
- `stderr` is the exact bytes.
- `files` lists each path whose state after the run differs from its pre-run bytes: `Sha256(digest, length)`, or `Rows(digest)` of the sorted rows of a DBM file.

`check` compares the status and both streams byte for byte, then compares the complete file inventory after the run with the expected tree: every pre-run file unchanged, every pre-run directory present, and the paths in `files`.
Cell, OS and architecture differences are explicit arms inside the value (`match CELL`, `cfg!(target_os = "macos")`, `cfg!(target_arch = "aarch64")`); no platform falls back to another's value.
Values over 200 bytes are files under `tests/fixtures/<utility>/`, named by content and included with `include_bytes!` or `include_str!`.

Volatile text uses masks: print-time clock fields, GLib diagnostic process IDs and times, the odd-length `PinyinIndexItem2` tail padding in DBM row values, eight tkrzw HashDBM clock bytes after the registered abort, and the isolated directory bytes (`replace_directory`).
Recapture is a separate step outside the test binaries ([the oracle pin](../runbooks/goldens-and-pins.md#3-the-oracle-pin)).
The frozen cases have no recapture tooling. A pin bump supplies and documents that step, with repeat-run stability checks and a review of the architecture, OS and policy variants.

## Frozen captures

`fixtures/w4/oracle-candidate-structure.txt` is the single candidate capture. `tests/common/candidate_fixture.rs` reads its structured rows and its `(input, rank, text)` projection, keeping input identity, row order, duplicates and the pin reference.
The `candidate_surface` test compares oxpinyin with it over the pinned data package ([candidate list](../design/conversion.md#the-candidate-list)).
A change to the capture's inputs moves the `candidate_surface` counts and needs a new pin capture, so it goes in its own commit with the reason.
No recipe regenerates the frozen captures; the regenerator belongs to [the next pin capture](../runbooks/goldens-and-pins.md#the-next-pin-capture).

The F-A and F-C captures are line-oriented text, one record per LF-terminated line, each a sequence of TAB-separated `key=value` fields:

| Family | Records | SHA-256 |
|---|---:|---|
| `fixtures/foundation/f-a.txt` | 15 | `6690f849f6361f97f6b26b11159b67d6737924534ebfb0a69d7722040ea76a40` |
| `fixtures/foundation/f-c.txt` | 46 | `1712555f148952fbc624976b8e11703f1af93e30c9f8ab32833eab0fc6735307` |

Every record carries this reference:

```text
libpinyin-2.11.92-074a2219c90feaf962d0d24f034514033ece5f99+model20-59c68e89d43ff85f5a309489499cbcde282d2b04bd91888734884b7defcb1155+dbm-tkrzw
```

- Fields: `schema=pinyin-capture-v1`, `pin_ref`, `family`, `case`, the `api_sequence` of `pinyin.h` calls, the escaped `input`, hexadecimal `flags`, and the outputs `parse_return`, `parsed_input_length`, `segments`, `candidate_total`, `candidates_hex` and `remainder`.
- Escapes: `\\`, TAB, CR, LF and other control bytes become `\\\\`, `\\t`, `\\r`, `\\n` and `\\xNN`.
- A segment is `canonical@begin:end:complete|partial`, with half-open byte offsets, so separators appear as gaps; `segments=-` means none. The first ten candidates are comma-separated lowercase hex UTF-8; `candidate_total` keeps the full count.
- Each family runs in a new empty user directory, calls no training, remembering, choosing or saving API, and never sets `DYNAMIC_ADJUST`. `pinyin_init` and `pinyin_fini` are family-scoped.

F-A uses `IS_PINYIN | PINYIN_INCOMPLETE | USE_DIVIDED_TABLE | USE_RESPLIT_TABLE` and records only the segmentation that the pin selected, over `ni`, `nihao`, `zhongguoren`, `zhuan`, `xian`, `fangan`, `xi'an`, `chang'an`, `nih`, `zhongg`, junk at three positions, empty input and a 4,096-byte junk input.
F-C uses `IS_PINYIN` and captures an off/on pair for each full-pinyin parser bit: incomplete parsing, tones, the divided and resplit tables, the ten ambiguity bits and the eight correction bits. The `force-tone` pair records no change at this surface.

## Session replay

The session-replay scenarios are authored, but every candidate they assert is one that the pin emitted in `fixtures/foundation/f-a.txt`, within what the mini vocabulary reaches.
They run through the engine session with fixture doubles over `fixtures/w4/mini-vocab.txt` and `fixtures/w4/mini-bigram.txt`, under incomplete pinyin and both split tables.

- `recorded_candidate_scenarios_use_direct_operations` (`src/editor/engine/session/selection/tests.rs`): `nihaozhongguo` (choose `你好`, decode `zhongguo`, choose `中国`) and `zhuan` (choose `传`, then reset; ibus-libpinyin asserts on this input).
- `src/editor/engine/session/lookup/tests.rs`: candidates from every segmentation, an initial-only tail, an apostrophe boundary, and the raw fallback.
- `src/editor/engine/session/tests.rs`: `reset_clears_the_composition_but_not_the_configuration`, and `arbitrary_characters_never_panic`, which appends every character in `U+0000..=U+00FF`, then `你` and `U+10FFFF`, and requires no panic and no error.

The harness reads no path, environment or clock and has no `cfg(target_os)`. The PR `test` job runs it on Linux and the nightly jobs on Windows and macOS.
