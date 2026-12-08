# Architecture

This page states which crate owns each behaviour, what each crate and module may depend on, and the design decisions that shape the code.
The algorithms and data structures are in the design pages: [input](design/input.md), [dictionary](design/dictionary.md), [conversion](design/conversion.md), [editor](design/editor.md) and [tools](design/tools.md).

## Crates

```mermaid
flowchart BT
    lib[oxpinyin<br/>library]
    capi[oxpinyin-capi<br/>libpinyin.so.15]
    zcapi[oxzhuyin-capi<br/>libzhuyin.so.15]
    ts[oxpinyin-tool-support]
    utils[oxpinyin-utils]
    repl[oxpinyin-repl]
    abi[oxpinyin-abi-tests]
    meas[tools/measurement]
    capi --> lib
    zcapi --> lib
    ts --> lib
    utils --> ts
    repl --> ts
    repl --> capi
    repl --> zcapi
    abi -. C ABI .-> capi
    abi -. C ABI .-> zcapi
    meas -. libloading .-> capi
    meas -. libloading .-> zcapi
    classDef shipped fill:#dfe,stroke:#383
    class lib,capi,zcapi shipped
```

Three crates are published (green): the library and the two C crates. The others are private and never ship.

| Crate | Role | unsafe | Portable |
|---|---|---|---|
| oxpinyin | The library. Its modules are in the [module table](#library-modules). | deny, with scoped exceptions in `dictionary` and `editor` | yes |
| oxpinyin-capi | `libpinyin.so.15`: all 79 `pinyin_*` exports, the SONAME, header and pkg-config through cargo-c. | allow | Linux |
| oxzhuyin-capi | `libzhuyin.so.15`: 52 symbols and its own SONAME, the `--enable-libzhuyin` counterpart over the same engine. | allow | Linux |
| oxpinyin-tool-support | Native command-line I/O and DBM adapters shared by the utilities and the REPL. | deny, with a scoped exception in `input` | Linux, macOS |
| oxpinyin-utils | The libpinyin utilities under their own names and interfaces ([tools](design/tools.md)). | forbid, except the segmentation stdout-close boundary | Linux, macOS |
| oxpinyin-abi-tests | `tools/abi`, the Rust test of `just abi`. It calls both C libraries as a C consumer under AddressSanitizer. | deny, with an exception in its test | Linux |
| oxpinyin-repl | One binary with the parser, lookup and C-facade [interactive modes](testing/upstream-test-coverage.md#interactive-modes). | deny, with scoped exceptions in its C-API drivers | Linux, macOS |

The published crates depend on no private crate, also for tests.
`tools/measurement` is independent of the product crates. Its `bisect` and `system-import-profile` binaries load either C library with `libloading`. Its shared workloads select no OS or CPU; whole platform modules hold the Linux, macOS and Windows counters, and only module declarations select a platform.
Every product crate links GLib, because the library links it ([native libraries](#native-libraries-and-unsafe-code)).

`just repl pinyin` (or `just repl parser2 -- --parser zhuyin`) runs the REPL over a temporary copy of `fixtures/w3`; writes are discarded on exit. `--backend bdb` or `--backend kyotocabinet` selects a peer backend.

## Repository layout

| Path | What |
|---|---|
| `src/`, `capi/`, `zhuyin-capi/`, `utils/`, `repl/`, `tool-support/` | The workspace packages in the [crate table](#crates) |
| [`ROADMAP.md`](../ROADMAP.md) | Current stage, pin and open work |
| [`docs/README.md`](README.md) | Index of every document, with its status |
| `tools/oracle/` | Pin build recipe ([oracle runbook](runbooks/oracle.md)) |

## Library modules

The library is one crate. Three public modules divide the behaviour: `input`, `dictionary` and `editor`.
The crate root re-exports nothing. Each public module keeps its implementation in private submodules, with visibility set item by item.
`__internal` is public and hidden from rustdoc. `conversion`, `marshal` and `util` are private.
The library has no feature for the C crates and no C code.

| Module | Submodules | Owns |
|---|---|---|
| `input` | `options`, `parser`, `scheme`, `corrections`, `direct`, `chewing_key`, `syllable_key`, `full_pinyin_index`, `syllables`, `zhuyin_map`, `string_tables` and the generated tables | The option bits, the packed `ChewingKey`, the `SyllableKey` inventory, the scheme tables and the three parsers ([input](design/input.md)). |
| `input` | `position` | `InputPos` and `Column` ([decision](design/editor.md#core-types)). |
| `input` | `graph`, `matrix` | The segment graph and the key matrix. |
| `dictionary` | `vocab`, `ucs4`, `phrase_item`, `single_gram`, `packed_records` | Tokens and entries, UCS-4 text, the `SingleGram` layout, the `PhraseItem` view and the retention of whole fixed-size records. |
| `dictionary` | `store` | The ordered key–value store traits and the three backends ([store seam](design/dictionary.md#the-store-seam)). |
| `dictionary` | `io` | The external-I/O boundary: the pin's C-library and GLib calls for configuration, locale, chunk files, the save path and diagnostics. |
| `dictionary` | `data` | The on-disk formats and the system-data readers. |
| `dictionary` | `user` | The user overlays, the learning state and the profile persistence of one context. |
| `dictionary` | `model` | The traits that the engine reads ([trait seam](design/editor.md#the-trait-seam)). |
| `conversion` | `candidate`, `nbest`, `constraint`, `phrase`, `error` | Candidate ranking, the n-best decoder, constraints, phrase segmentation and `EngineError` ([conversion](design/conversion.md)). |
| `editor` | `engine` | The storage-free session: composition state, candidate construction, selection and training plans. |
| `editor` | `runtime` | The one assembly point: it opens a system directory and a user store and hands out the merged models. |
| `editor` | `flavor`, `context`, `instance`, `session`, `candidates`, `error`, `sort_options` | The core types ([editor](design/editor.md)). |
| `editor` | `cursor`, `parse`, `offsets`, `lookup`, `publish`, `predict`, `choose`, `remember`, `aux_text`, `import`, `export_rows` | The operations behind the session and context methods. |
| (private) | `marshal` | GLib's two phrase-text encodings, `g_utf8_to_ucs4` and `g_ucs4_to_utf8`. |
| (private) | `util` | The stable sort and the generated string tables; in test builds, `tests::pin_site_of`, which reads the pin site of an assert that a test provokes. |

### Module dependencies

```mermaid
flowchart BT
    store[dictionary::store]
    io[dictionary::io]
    input[input]
    ucs4[dictionary::ucs4]
    packed[dictionary::packed_records]
    values[dictionary values<br/>vocab, single_gram, phrase_item]
    model[dictionary::model]
    data[dictionary::data]
    user[dictionary::user]
    marshal[marshal]
    conv[conversion]
    sortopts[editor::sort_options]
    err[editor::error]
    engine[editor::engine]
    runtime[editor::runtime]
    ops[editor operations<br/>context, session, ...]
    capi[C crates]
    values --> ucs4 & packed
    model --> values & input
    data --> store & io & model & input
    user --> data & store & io & model
    marshal --> values
    conv --> input & model
    err --> conv
    engine --> input & model & conv & sortopts
    runtime --> engine & user & data & io & marshal & err
    ops --> runtime & engine & conv & user & marshal & err & sortopts
    capi --> ops
```

The layers are, from the bottom, `input`, `dictionary`, `conversion` and `editor`. No module depends on a module above it.

- `store` and `io` depend on no other module, so the native bindings stay below every behaviour. `util` is below every module.
- Only `data` and `user` name `store`. The rest of `editor` reaches the backend through them, and the C crates through `editor`.
- `editor::engine` names no storage module. It reads the models only through `dictionary::model`.
- No module below `editor::runtime` depends on it.
- Callers name each item through its owning module.

Tests may cross these edges to share fixtures.
The fixture doubles are one file, `tests/common/fixture_doubles.rs`, which each test target includes with `#[path]`.

Items are `pub(crate)` or private by default; the crate warns on `unreachable_pub`, and the workspace on `unnameable_types`.
The tools, the fuzz targets and the test fixtures reach shared internals through `oxpinyin::__internal`, which re-exports each item under its owning module's path. Any Rust crate can import it, but it is not a supported interface. Code that only the tools use and that needs no library internals belongs in `oxpinyin-tool-support`.

### Native libraries and unsafe code

Every build links the C library through the `libc` crate and GLib through `glib-sys`; the pin's `g_build_filename`, `g_free` and `g_rename` calls make GLib a requirement.
The store backend is the [selected backend](#backend-selection).

Unsafe code is confined by module:

- The crate root denies `unsafe_code`. Each top-level module that needs none carries `#[forbid(unsafe_code)]`.
- In `dictionary`, only `io` (its native calls) and each backend's binding modules (`bdb::ffi`, `kyotocabinet::bridge`, `kyotocabinet::ffi`, `tkrzw::bridge`) carry a scoped `#[expect(unsafe_code)]`.
- In `editor`, only `candidates::c_text` does ([decision](design/editor.md#the-candidate-list)).
- Each C crate defines its own unsafe marshalling helpers. The C crates duplicate such code because a published crate cannot share source with another, and sharing it would need a fourth published crate.
- Every unsafe block carries a `// SAFETY:` comment. Clippy checks that the comment is there; review checks the reason.

### Facades

Both C crates use the context and instance types of `editor` ([C glue](design/editor.md#c-glue)).
`PhoneticKey` and its renderers are in `input`; the C crates' `keys.rs` holds only the exports and the failure shapes.
The zhuyin cut follows the pin's boundary: a facade crate, a version script and a configure flag, not a split inside the engine.
`ENABLE_LIBZHUYIN` does not remove chewing from `libpinyin.so`, and `libpinyin.ver` always exports `pinyin_parse_chewing` and `pinyin_get_zhuyin_string`.
No symbol is feature-gated, so a bopomofo-only facade would be a new crate with no export moved.
The REPL's `pinyin` and `zhuyin` modules drive the C entry points and hold the REPL's unsafe code.

## Backend selection

Every build of the library enables exactly one of the `tkrzw`, `kyotocabinet` and `bdb` features.
The root `build.rs` checks this before it probes native libraries or generates code.
`DefaultStore` is a `#[cfg]` alias for the selected backend. Cargo enables `tkrzw` by default; `--no-default-features --features <backend>` selects a peer ([backend runbook](runbooks/backends.md)).
This follows libpinyin's `--with-dbm` model.

Decision: runtime dispatch and fallback between backends were rejected. The pin compiles one backend in, and the backend's file formats are part of the profile.

tkrzw is the only backend that oxpinyin maintains; the [compatibility policy](findings/compatibility-policy.md#backends-and-user-data) gives the reason.
Kyoto Cabinet and Berkeley DB stay until distributions ship a sound libtkrzw.
[Setup](runbooks/setup.md) gives each platform's source of tkrzw, and [verification rule 10.2](runbooks/verification.md#10-ci-merge-conditions) the backend of Linux CI.

A save makes the pin's synchronisation call for the selected backend (`ngram_tkrzwdb.cpp:80`, `ngram_kyotodb.cpp:102`, `ngram_bdb.cpp:103` at `074a2219`). Durability is the backend's durability for that call.

## Dependencies

The [Rust/C++ interoperability ruling](findings/compatibility-policy.md#rust-cpp-interoperability) governs native bindings.

- tkrzw and Kyoto Cabinet bind with CXX over the concrete classes the pin uses (`src/dictionary/store/{tkrzw,kyotocabinet}/bridge.rs`, each with an `adapter.cc`). No bridge function returns `Result`, so a C++ exception ends the process, as it ends the pin's.
- Berkeley DB binds through its C API, `db.h`, with bindgen over the system headers.
- `system-deps` finds tkrzw and Kyoto Cabinet through their `.pc` files and Berkeley DB without one ([discovery and overrides](runbooks/backends.md#discovery-and-overrides)).
- On Linux the cdylibs hide the cxx runtime symbols through `--exclude-libs`; on macOS the shipped relink hides them ([export gate](packaging.md#export-gate)).
- `dictionary::io` calls the C library through `libc` with no build step ([external I/O rules](findings/compatibility-policy.md#external-io)). The core declares C `stderr` and the support crate declares `stdout`, which `libc` does not name.

Decisions:

- Kyoto Cabinet's `kclangc.h` C API was rejected. It reaches every class through `PolyDB`, which keeps more of the library resident than the pin's direct construction of `TreeDB`, `HashDB`, `StashDB` and `ProtoTreeDB`.
- A pure-Rust database was rejected: the backend's own files are the profile format.
- `thiserror` is used for `Display`, `Error` and plain `From` conversions. A conversion with its own semantics, such as `TableError`'s `From<StoreError>`, stays handwritten.
- `fst` was rejected for the prefix tables: it was slower than the existing binary search.
- `zerocopy` was rejected: the fixed headers have few little-endian fields, some readers must check fields in order, and variable-length records still need explicit strides and bounds checks.
- `arrayvec` was rejected: the bounded collections already stay inline (`SmallVec` in `dictionary::user::user_index`) or use plain arrays (`conversion::nbest`).

## Assembly and data path

Engines are assembled in one place, `editor::runtime`: the system tables, the unigram model, λ, a persistent or transient user store, the addons and the punctuation.
The editor and the C crates use that assembly, so the native and C paths cannot diverge.
`runtime` also feeds the user-count overlay (the arithmetic is in `data`'s `*_with_user_delta` methods) and merges the suggestion rows (`editor::runtime::merge_suggestion_rows`).

`data` reads the pinyin and phrase DBMs, the `MemoryChunk` files, `bigram.db`, `punct.bin` and the addon DBMs lazily ([system data files](design/dictionary.md#system-data-files)).
`table.conf` decides which libraries exist and supplies λ and the versions that the user profile is checked against.
The caller supplies the system directory to `Runtime`; no distribution layout is detected.
`user` owns the user data over `DefaultStore` ([user store](design/dictionary.md#the-user-store)). `UserStore::open_transient` opens the pin's NULL-user-directory session in memory, with no profile reads or writes.

The engine is independent of frameworks. Configuration and backend handles come in as data, `runtime` owns the storage paths, and no portable module uses `cfg(target_os)`.
Neither libpinyin nor the engine has a settings store or a configuration-file parser; engine weights and language-model order are never user configuration.
Frontends handle key dispatch and preedit display through the C API ([native Rust policy](findings/compatibility-policy.md#native-rust-implementation)).

The supported interfaces are the C APIs/ABIs, the `oxpinyin` Rust API and the pin-compatible tools ([interface ruling](constitution.md#external-interfaces)).
The ABI gate checks the exact export set and how a consumer releases each pointer that the C ABI returns ([allocator-pairing register](findings/abi-allocator-pairing.md)).

## Threat model

The assets are host-process memory, learned profile data, compatibility with the pin, and release integrity.
The input boundaries are C arguments, input text, configuration, and on-disk system and user data.
Callers meet the [Pinyin safety rules](https://github.com/shenghaoc/oxpinyin/blob/main/capi/src/lib.rs#L22) and [Zhuyin safety rules](https://github.com/shenghaoc/oxpinyin/blob/main/zhuyin-capi/src/lib.rs#L22), including handle and borrowed-object lifetimes.
The [native libraries](#native-libraries-and-unsafe-code) run in the host process and are not sandboxed.
Malformed data and native failures can end that process under the [deliberate-abort policy](findings/compatibility-policy.md#failure-behaviour).

**Shared static slots.** A caller finishes reading or copying a returned key or key-rest pointer before any call, from any context, that can overwrite the same static slot. Key and key-rest getters use separate slots, and the two C libraries have separate storage (`KEY_SLOT` and `KEY_REST_SLOT` in each crate's `cursor` module).

Safety mechanisms, by what holds them:

| Mechanism | Holds |
|---|---|
| Safe Rust in the core | Fallible lookups return `Option` or `Result`, so a NULL dereference cannot be written. Lifetimes reject a dangling reference. Owned, bounds-checked candidate lists have no invalidated iterator. On-disk data is parsed byte by byte with bounds checks, so a misaligned read becomes a parse error. `Drop` releases every handle whose owner is dropped; an abort and the explicit leaks below skip it. |
| The C boundary contract | A `// SAFETY:` argument per unsafe block, NULL and invalid-input coverage for every C symbol, an oracle-backed test under the [E2E I/O rule](findings/compatibility-policy.md#the-e2e-io-compatibility-rule), and `just abi` under AddressSanitizer with leak detection. |
| Failure policy | A panic only where the pin asserts or aborts ([failure behaviour](findings/compatibility-policy.md#failure-behaviour)). The crate denies `clippy::panic` and `clippy::unreachable` outside tests, and the fuzz targets exercise the decision paths. |
| Backend choice | The Berkeley DB backend opens no environment handle, as the pin does, so it has no locking subsystem and leaves no lock files (`src/dictionary/store/bdb/ffi.rs`). |
| Explicit leaks | A `mem::forget` leak appears only where a backend teardown matches the pin's (`tkrzw`, `kyotocabinet`) and in tests. |

The language does not prevent memory growth or crashes inside a foreign library; the backends and GLib are outside it.
The [upstream defects](findings/upstream-defects.md) register lists the pin's memory-safety defects.

Learned profile data follows the [save cycle](design/dictionary.md#the-save-cycle): Pinyin stages every file and then renames them one by one; Zhuyin renames each file as it writes it and can report success despite a soft write, rename or marker failure (`save_reporting` in `src/dictionary/user/persistence.rs`).
The chunk save ignores the result of its `fsync` and does not sync directories (`src/dictionary/io/native.rs`).
So a save that reports success does not guarantee that every file was replaced, that the profile was replaced as a whole, or that the result survives power loss.
[Raw store scans](https://github.com/shenghaoc/oxpinyin/blob/main/src/dictionary/store/mod.rs) define their own limits when writes occur during a visit (`RawReadStore::scan_raw`).
A live `memmap2` backing file is not modified or truncated; using a mapping after such a change is undefined behaviour (`Mapping` in `src/dictionary/io/chunk.rs`).

Compatibility follows the [C and persistent-data contract](findings/compatibility-policy.md#decision-order), with its accepted safety differences.
For release integrity, [external workflow actions](../.github/workflows/) are pinned by commit SHA, and the [toolchain file](../rust-toolchain.toml) and lockfiles ([Cargo](../Cargo.lock), [fuzz](../fuzz/Cargo.lock), [uv](../uv.lock)) record build inputs.
The distribution images are rolling ([packaging](packaging.md#release-artifacts-release-packagesyml)), and [vcpkg.json](../vcpkg.json) has no builtin baseline.
The [release `SHA256SUMS`](packaging.md#release-artifacts-release-packagesyml) checks artifact integrity against a trusted manifest; it does not establish publisher authenticity.
