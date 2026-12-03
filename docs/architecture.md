# Architecture

This page is for contributors: it states which crate owns each behaviour and what each crate may depend on.

## Crates

Three workspace crates are published. The core library holds the engine and the two C crates expose the C interfaces. The five private crates supply the command-line tools, the ABI tests and the measurement binaries.

| Crate | Role | unsafe | Portable | Ships |
|---|---|---|---|---|
| oxpinyin | The library. Its modules are in the [module table](#library-modules). | deny, with scoped exceptions in `input` and `store` | yes | yes |
| oxpinyin-capi | `libpinyin.so.15`, all 79 `pinyin_*` exports, and the SONAME/header/pkg-config through cargo-c. | allow | Linux | yes |
| oxzhuyin-capi | `libzhuyin.so.15`, with 52 symbols and its own SONAME. The `--enable-libzhuyin` counterpart uses the same engine/chewing surface as oxpinyin-capi. | allow | Linux | yes |
| oxpinyin-tool-support | Native command-line I/O and DBM adapters shared by the utilities and REPL. | deny, with a scoped exception in `input` | Linux, macOS | never |
| oxpinyin-utils | libpinyin's utilities under their own names and interfaces, using the library's native I/O and storage operations (`docs/findings/external-io-boundary.md`): the table generators, the K-mixture-model utilities on the pin's `FlexibleBigram` container, `k_mixture_model_to_interpolation`, the segmentation trio, the storage trio and the five n-gram/interpolation utilities (`gen_unigram`, `gen_ngram`, `gen_deleted_ngram`, `estimate_interpolation`, `eval_correction_rate`). | forbid except the segmentation stdout-close boundary | Linux, macOS | never |
| oxpinyin-abi-tests | `tools/abi`: the Rust test of `just abi`. It calls both C libraries as a C consumer under AddressSanitizer. | deny, with an exception in its test | Linux | never |
| oxpinyin-repl | One nonshipping binary with ten interactive parser, lookup and C-facade modes. `just repl` supplies disposable mini data; no timing loops. | deny, with scoped exceptions in its C-API drivers `pinyin` and `zhuyin` | Linux, macOS | never |

The utilities and REPL depend on `oxpinyin-tool-support`. It depends on the core library. The REPL also depends on both C crates, which its C-API drivers call. The published crates have no dependency on any private crate, including for tests.

The measurement package is independent of the product crates.
`tools/measurement` owns the nonshipping `bisect` and `system-import-profile`
binaries. They load either subject through the C ABI with `libloading`.
Shared workloads contain no OS or CPU selection. Whole platform modules own
Linux profiling and allocator diagnostics, macOS process counters and image
identity, and Windows process counters, file and dependency identity.
Only module declarations select platforms.

Every product crate links GLib, because the library links it ([native libraries](#native-libraries-and-unsafe-code)).

### Running the utilities and the REPL

To run or test a utility, select its Cargo package, for example
`cargo run --locked -p oxpinyin-utils --bin ngseg -- --help`.

`oxpinyin-repl` is an interactive shell for the library's test modes, such as `pinyin` and `parser2`.
Run `just repl pinyin` (or `just repl parser2 -- --parser zhuyin`).
Each invocation copies `fixtures/w3` to a temporary directory; training and other writes are discarded on exit.
Select a backend with `--backend bdb` or `--backend kyotocabinet`.
The two text-table modes also stage the authored `fixtures/datagen-toned` text tables.

## Repository layout

| Path | What |
|---|---|
| `src/`, `capi/`, `zhuyin-capi/`, `utils/`, `repl/`, `tool-support/` | The workspace packages in the [crate table](#crates) |
| [`ROADMAP.md`](../ROADMAP.md) | Current stage, pin and open work |
| [`docs/constitution.md`](constitution.md) | Project rules and supported external interfaces |
| [`docs/source-policy.md`](source-policy.md) | Source-reading method, compatibility decisions and stage rules |
| [`docs/runbooks/`](runbooks/README.md) | How to: backends, the oracle and differentials, Callgrind and Massif recipes, goldens and pins, releases |
| [`docs/findings/`](findings/README.md) | Decisions and divergence records, indexed with a status for each file |
| [`docs/testing/`](testing/README.md) | Corpus pipeline, oracle environment, fixture formats |
| [`docs/packaging.md`](packaging.md) | cargo-c packaging and installed-tree layout |
| [`docs/performance.md`](performance.md) | Measured resource use |
| `tools/oracle/` | Pin build recipe ([oracle runbook](runbooks/oracle.md)) |

## Library modules

The library is one crate. Three public modules at the crate root divide the behaviour: `editor`, `input` and `dictionary`. The crate root re-exports nothing. Each public module holds its implementation in private submodules, and visibility is set item by item.
`__internal` is public and hidden from Rustdoc. `conversion`, `marshal` and `util` are private; `editor` and `dictionary` export their public items. The library has no feature for the C crates and no C code: each C crate holds its own C-side code, as each glue file of the pin does.
Each row names what the submodules own.
The next section states which modules they may depend on.

| Public module | Submodules | Owns |
|---|---|---|
| `input` | `options`, `parser`, `scheme`, `corrections`, `direct`, `chewing_key`, `chewing_key_data`, `syllable_key`, `full_pinyin_index`, `syllables`, `zhuyin_map`, `string_tables` | The parser layer: the option bits, the packed `ChewingKey` and its renderers, the dense `SyllableKey` inventory, the scheme tables, the correction choices, and the full-pinyin, double-pinyin and zhuyin parsers. The generated table sources sit beside them (`table_data/`, `content_table_source.rs`, `chewing_key_tables.rs`, `tone_symbols.rs`). |
| `input` | `position` | `InputPos`, a byte position in the raw keys, and `Column`, an index into the columns of the key matrix. The two types do not mix. The session methods take and return them, and only the C boundary makes one from a number. |
| `input` | `graph` | The weighted segment graph and the decoder over it. |
| `input` | `matrix` | The key matrix of a parse: the scan keys, the scan matrix and the placed topology. |
| `dictionary` | `vocab`, `ucs4`, `phrase_item`, `single_gram`, `packed_records` | Syllable keys, phrase tokens, UCS-4 phrase text, the `SingleGram` value layout and operations, and the `PhraseItem` view that every layer reads an item through. |
| `dictionary` | `store` | The ordered key–value store traits and the three DBM backends, `DefaultStore` included. |
| `dictionary` | `io` | The external-I/O boundary: the pin's C-library and GLib calls for configuration, locale, chunk files, the save path and diagnostics. |
| `dictionary` | `data` | The shared on-disk formats and the system-data readers: the row and chunk formats, the pinyin and phrase tables, the phrase libraries, the bigram, punctuation, `table.conf` and the user-file names. |
| `dictionary` | `user` | The user overlays, the learning state and the profile persistence of one session: the user phrase arenas, the user pinyin index and phrase table, the user bigram, the live system items and the save cycle. |
| `dictionary` | `model` | The dictionary and language-model contracts that the system data and the user store implement and the decoder reads. |
| `conversion` (private) | `candidate`, `nbest`, `constraint`, `phrase`, `error` | Candidates and their ranking, the n-best sentence decoder with its constraint store, phrase segmentation and `EngineError`, the error of the decoder. |
| `editor` | `engine` | Session state, candidate construction, selection, constraints, the n-best decoder and training plans. It is storage-free: it reads the system and user models only through the `dictionary::model` traits. |
| `editor` | `runtime` | The engine assembly: it opens a system data directory and a user store, and hands out sessions over the merged models. |
| `editor` | `flavor`, `context`, `instance`, `session` | The core types. `Flavor` is sealed, with the uninhabited markers `Pinyin` and `Zhuyin`. `Context<F>` owns the runtime, the option word and the schemes. `Instance<F>` holds the composition state and the candidates of the last guess. `Session<'a, F>` borrows both for one operation, and every instance operation is one of its methods. A method that one library has alone is inherent on that flavour. The engine reads the flavour through one internal `Law` value, which a constant on the sealed trait sets. |
| `editor` | `error` | One error enum for each session operation that can fail: `ParseError`, `SegmentError`, `GuessError`, `CandidatesError`, `ChooseError`, `ChoosePredictedError`, `RemoveError`, `RememberError`, `TrainError` and `CharacterOffsetError`. `SaveError`, `MaskOutError`, `AddonLoadError` and `BigramExportError` are with their operations in `context` and `export_rows`. An enum holds only the failures that the pin returns and the registered refusals. |
| `editor` | `candidates` | `Candidates<F>`: the rows of one guess, with the text of every row in one buffer. A guess clears the list and fills it again, so a guess of the same size allocates nothing. A row gives its kind (`F::CandidateKind`) and a `Copy` `CandidateKey`: the token, the span and the n-best rank that a choose reads. The C crates return pointers to these rows. A row keeps the address of its text, so it gives its text from the row alone: `Candidate::text_c_str` gives the C string, and `Candidate::text` reads that string as `&str`. `text_c_str` is in `candidates::c_text`, the one C-facing item of `editor` and its one module with unsafe code. |
| `editor` | `cursor`, `parse`, `offsets`, `lookup`, `publish`, `predict`, `choose`, `remember`, `aux_text`, `import`, `export_rows` | The operations behind the session and context methods: the parse modes, the candidate lookup and the fill of the candidate list, the cursor and offset laws, prediction, the remember walk, the choose methods and their store writes, the auxiliary text, and phrase import and export. |
| (private) | `marshal` | The two byte encodings of phrase text that GLib defines, `g_utf8_to_ucs4` and `g_ucs4_to_utf8`, as public methods of `PhraseText` and of the sentence item. Both glue files of the pin call GLib for them. |
| (private) | `util` | The stable sort body and the generated string tables. |

`fixture_doubles` and `parser_rows` are test-only modules.

### Module dependencies

The layers are, from the bottom: `input`, then `dictionary`, then `conversion`, then `editor`. No module depends on a module above it. `marshal` sits between `dictionary` and `conversion`: it names `input` and `dictionary` only. `util` is below every module.
Inside the crate, callers name each item through its owning module.
Within the layers, a submodule may depend on the modules that this table names.
The table states the rule for production code.

| Module | May depend on |
|---|---|
| `editor::engine` | `input`, `dictionary::model` and the value modules of `dictionary`, and `conversion`. |
| `dictionary::store` | No other module. |
| `dictionary::io` | No other module. |
| `dictionary::data` | `store`, `io`, `model`, `vocab`, `single_gram`, `phrase_item`, `input::parser`. |
| `dictionary::user` | `data`, `store`, `io`, `model`, `vocab`, `single_gram`, `phrase_item`, `packed_records`, `input::parser`. |
| `editor::runtime` | `engine`, `error`, `user`, `data`, `io`, `model`, `vocab`, `input`, `marshal`. |
| The other `editor` submodules | `runtime`, `engine`, `conversion`, `user`, `data`, `io`, `marshal`. |
| `marshal` | `input` and `dictionary`. |

The rules that follow from the table:

- `input` names no other layer. `dictionary` names `input`. `conversion` names `input` and `dictionary`. `editor` names all three.
- The non-test code of the C crates uses only the public API of the three public modules; only their fuzz probes (`cfg(fuzzing)`) name `__internal`. Each C crate has its own copy of the glue logic that it needs: C string and file-name decoding, the binding of C `stderr`, and the text of each line that the pin's glue writes there. The library reports each such event as typed data at the point where it happens: `OpenError` carries the cause and the path, and an event that does not end the call goes to the sink that the operation borrows (`editor::Event`). The lines that the pin's engine writes stay in the library. The library decides each failure itself: it panics where the pin asserts and returns the error enum of the operation where the pin returns failure ([failure behaviour](findings/compatibility-policy.md#failure-behaviour)), so a C entry point maps an `Err` to the pin's failure result and classifies nothing. A C entry point calls a method for each operation; the engine logic behind it stays in `oxpinyin`.
- No module below `editor::runtime` depends on it.
- `editor::engine` depends on no storage module: not on `store`, `data`, `user` or `runtime`.
- Only `data` and `user` name `store` directly. `runtime` and the rest of `editor` reach the backend through them, and the C crates reach it through `editor`.
- `store` and `io` depend on no other module, so the native bindings stay below every behaviour.

Tests may cross these edges to share fixtures. For example, the `data` tests open the fixture directories that `user`'s test support builds.

The data generators in `oxpinyin-utils` use `dictionary::data::chunk_format` for the `MemoryChunk` header and checksum and `dictionary::data::phrase_library` for the `SubPhraseIndex` payload.
They use `dictionary::data::row_format` for DBM keys and index and punctuation values, `single_gram` for bigram values, and `data` for library names.
They reach these modules through `oxpinyin::__internal`, which re-exports each item under its owning module's path.
Readers and writers share one layout definition per format.

Items are `pub(crate)` or private by default, and the crate warns on `unreachable_pub`. An item is `pub` only when a public module or `__internal` exports it. The workspace warns on `unnameable_types`: each type that a public signature can reach has a public name. Owners re-export the items that other modules need. A struct field is public only on a plain value that outside callers build or read by field.

The tools, the fuzz targets and the test fixtures call shared engine, storage and native I/O operations through `oxpinyin::__internal`; they take an item from a public module when one exports it. Rustdoc hides this unsupported workspace interface. Any Rust crate can still import it. The split follows libpinyin’s separation of internal archives and utility code. Code that only the tools use and that needs no library internals belongs in `oxpinyin-tool-support`.

The fixture `Dictionary`/`LanguageModel` doubles are one source file, `tests/common/fixture_doubles.rs`.
Each test target that needs them includes the file with `#[path]`, so no shared test crate can close a dependency cycle through the library.
The production build graph carries no test doubles.

### Native libraries and unsafe code

The library links native libraries.
This is a rule, not a build option:

- Every build links the C library through the `libc` crate and GLib through `glib-sys`.
  `input`'s native module makes the pin's `g_build_filename`, `g_free` and `g_rename` calls, so GLib is not optional.
  The utilities use the same GLib dependency for their native option calls.
- See [backend selection](#backend-selection) for the native store dependency.

Unsafe code is confined by module:

- The crate root denies `unsafe_code`.
- Each top-level module that needs no unsafe code carries `#[forbid(unsafe_code)]` on its `mod` line in the crate root. `dictionary` (the native bindings in its `io` and `store` modules) and `editor` do not.
- In `input`'s production code, only the `native` module carries a scoped `#[expect(unsafe_code)]`. The one test-only exception is `input::config::tests::numeric_locale`, which queries and restores the process numeric locale.
- In `store`, only each backend's binding modules carry one: `bdb::ffi`, `kyotocabinet::bridge`, `kyotocabinet::ffi` and `tkrzw::bridge`.
- Every unsafe block carries a `// SAFETY:` comment. The private tool I/O module shares the core FILE and CRT primitives.
- Each C crate defines its own unsafe ABI marshalling helpers. Clippy checks their blocks for safety comments, and review checks the reasons. The core `marshal` module forbids unsafe code. In the library, only `dictionary` (the native bindings) and `editor::candidates::c_text` (one method, under a scoped `#[expect(unsafe_code)]`) have unsafe code. A safe form of that method needs each row to own or share its text, which costs an allocation or a reference count for each row of each guess.

### Chewing keys

The parser layer holds the shared chewing-key machinery: the packed `ChewingKey` (the pin's two-byte bitfield word, `#[repr(C)]`, with size and alignment asserted), its six display renderers and the frozen `content_table` and `chewing_key_table`.
The capi facade's `keys.rs` holds only `#[no_mangle]` wrappers and failure-shape handling.
The three `parse_one_key` seams stay methods on the scheme parsers, because they consume parser tables that the parser layer owns (`zhuyin_map`, the double-pinyin scheme tables and the alias-gated syllable inventory).
The zhuyin cut follows the pin's boundary: a facade file, a version script and a configure flag, never a split inside the engine.
`ENABLE_LIBZHUYIN` does not remove chewing from `libpinyin.so`, and `libpinyin.ver` always exports `pinyin_parse_chewing` and `pinyin_get_zhuyin_string`.
No symbol is feature-gated, so a bopomofo-only facade would be additive: a new facade crate that depends on the library, with no existing export moved.

### Facades

Both C crates use the shared context and instance state machines in `editor`.
The REPL owns the C-facade drivers, its modules `pinyin` and `zhuyin`. They call the existing C entry points, and the REPL keeps its unsafe code in them. The private support crate owns the parser and lookup adapters, which call the core graph, matrix and decoder operations. The utilities forbid unsafe code.
`runtime` assembles the dictionary, language-model and user handles for each session.
Each C crate forwards its backend selection to the library.

## Backend selection

Every build of the library, including the C libraries, enables exactly one of the `tkrzw`, `kyotocabinet` and `bdb` features.
The root `build.rs` checks this before probing native libraries or generating code.
`DefaultStore` is a `#[cfg]` alias for the selected backend.
Cargo enables `tkrzw` by default.
Select a peer with `--no-default-features --features <backend>`.
See the [backend runbook](runbooks/backends.md) for commands.
This follows libpinyin's `--with-dbm` model.
Runtime dispatch and fallback are not added.

tkrzw is the only default and the only backend that oxpinyin maintains; the [compatibility policy](findings/compatibility-policy.md#backends-and-user-data) gives the upstream reason.
Kyoto Cabinet and Berkeley DB stay only until distributions ship a sound libtkrzw, and are then removed.
The store backends are system native-library dependencies; [setup](runbooks/setup.md) gives the source of each platform's tkrzw.
[Verification rule 10.2](runbooks/verification.md#10-ci-merge-conditions) states the backend of Linux CI.
Debian release packages and oracle/reference images retain Debian's library.
The peer matrix remains on Linux.

A save makes the pin's synchronisation call for the selected backend (`ngram_tkrzwdb.cpp:80`, `ngram_kyotodb.cpp:102` and `ngram_bdb.cpp:103` at `074a2219`).
Durability is therefore the backend's durability for that call; oxpinyin promises nothing beyond it.

## Dependencies

The [Rust/C++ interoperability ruling](findings/compatibility-policy.md#rust-cpp-interoperability) governs native bindings.

A Rust library is used as Rust.
The tree has no pure-Rust database backend.
`glib-sys` binds a C library.
Kyoto Cabinet, tkrzw and Berkeley DB link to the distribution's libraries.
Berkeley DB is used through its official C API, `db.h`, with bindgen over system headers.
tkrzw binds with CXX over the concrete classes the pin uses (`src/dictionary/store/tkrzw/bridge.rs`, with the semantic adapter `adapter.cc`).
The library finds the backends with `system-deps`: tkrzw and Kyoto Cabinet through their `.pc` files, and Berkeley DB without pkg-config, because the distributions and Homebrew install no `.pc` file for it.
The `SYSTEM_DEPS_BDB_*` overrides reach a Berkeley DB outside the defaults ([discovery and overrides](runbooks/backends.md#discovery-and-overrides)).

Kyoto Cabinet is used as libpinyin uses it.
Kyoto Cabinet binds with CXX over the concrete classes the pin uses (`src/dictionary/store/kyotocabinet/bridge.rs`, with the semantic adapter `adapter.cc`), under the `kyotocabinet` feature.
It constructs `TreeDB`, `HashDB`, `StashDB` and `ProtoTreeDB` from build-time headers.
No bridge function returns `Result`, so a C++ exception terminates the process, as it ends the pin's.
Like libpinyin, it depends on the system library's C++ ABI.
Constructing the concrete classes directly, as the pin does, keeps the pin's libkyotocabinet residency; `kclangc.h` reaches every class through `PolyDB`, which keeps more of the library resident.
The facades import 68 `kyotocabinet::` names, 67 among the pin's 77.
On Linux, the cargo cdylibs hide the cxx runtime symbols of both bridges through `--exclude-libs`; on macOS, the cargo cdylibs export them and the shipped relink does not ([export gate](packaging.md#export-gate)).

`input` calls the C library through the `libc` crate, with no build step; the [C-library call and macro-check rules](findings/compatibility-policy.md#external-io) apply.
The core declares the C library's `stderr` and the private support crate declares `stdout`, which `libc` does not name. Both crates call GLib through `glib-sys`. The private crate supplies the utilities' GLib option calls and reads the C++ streams' lines with `std::io`.

### Dependency decisions

- `thiserror` is used.
  Error types derive `Display`, `Error` and plain `From` conversions with it.
  A conversion with its own semantics, such as `TableError`'s `From<StoreError>`, stays handwritten.
- `fst` is not used for the prefix tables.
  It was slower there than the existing binary search.
- `zerocopy` is not used.
  The fixed headers contain only a few little-endian fields.
  Some readers must check fields in order, and variable-length records still need explicit stride calculations and bounds checks.
- `arrayvec` is not used.
  The bounded collections already stay inline, as the `SmallVec` `QueryKey` in `dictionary::user::user_index` does, or use plain arrays, as `editor::engine::nbest` does.

## External I/O

`input` owns the bidirectional external calls, in its scoped unsafe modules.
Library configuration read/write and locale belong to `oxpinyin::dictionary::io`.
The [external I/O boundary](findings/external-io-boundary.md) covers chunks, save and rename, diagnostics, and tools.
All five stages are implemented.
The C crates retain ABI marshalling.
`store` retains the DBM backends.

`data` owns the native system-data readers.
`user` owns the libpinyin session's user data: the user phrase arenas, the pin's user bigram container, the live system items and the user-file persistence over `DefaultStore`. There is no format-version row, which matches the unversioned user files ([user store §4](findings/user-store.md#4-persistence-and-the-save-cycle)). `UserStore::open_transient` opens the pin's NULL-user-directory session in memory, with no profile reads or writes; facade train and save refuse for it before they change training, locale or dirty state.

### Threat model

The assets are host-process memory, learned profile data, compatibility with the pin, and release integrity.
The input boundaries are C arguments, input text, configuration, and on-disk system and user data.
Callers must meet the [Pinyin Safety rules](https://github.com/shenghaoc/oxpinyin/blob/main/capi/src/lib.rs#L23) and [Zhuyin Safety rules](https://github.com/shenghaoc/oxpinyin/blob/main/zhuyin-capi/src/lib.rs#L23), including handle and borrowed-object lifetimes.
The [native libraries](#native-libraries-and-unsafe-code) run in the host process and are not sandboxed.
Malformed data and native failures can terminate that process under the [deliberate-abort policy](findings/compatibility-policy.md#failure-behaviour).

**Shared static-slot rule.** A caller must finish reading or copying a returned key or key-rest pointer before any call from any context that can overwrite the same static slot, and must prevent such calls during that read or copy.
Key and key-rest getters use separate slots, and the two C libraries have separate storage ([Pinyin slots](https://github.com/shenghaoc/oxpinyin/blob/main/capi/src/cursor.rs#L28), [Zhuyin slots](https://github.com/shenghaoc/oxpinyin/blob/main/zhuyin-capi/src/cursor.rs#L18)).

Learned profile data follows the [save cycle](findings/user-store.md#4-persistence-and-the-save-cycle): Pinyin stages files and then renames them individually; Zhuyin can report success despite soft write, rename, or marker failures ([save implementation](https://github.com/shenghaoc/oxpinyin/blob/main/src/user/persistence.rs#L2031)).
The explicit chunk fsync result is ignored, and the save path does not sync directories ([native chunk save](https://github.com/shenghaoc/oxpinyin/blob/main/src/input/native.rs#L603)).
A save that reports success does not guarantee that every file was replaced, that the profile was replaced as a whole, or that the result survives power loss.
[Raw store scans](https://github.com/shenghaoc/oxpinyin/blob/main/src/store/mod.rs#L565) define their own limits when writes occur during visits.
Live `memmap2` backing files must not be modified or truncated; using a mapping after such a change can cause undefined behavior ([mapping owner](https://github.com/shenghaoc/oxpinyin/blob/main/src/input/chunk.rs#L240)).

Compatibility remains governed by the [C and persistent-data contract](findings/compatibility-policy.md#decision-order), including its accepted safety differences.
For release integrity, [external workflow actions](../.github/workflows/) are pinned by commit SHA, and the [toolchain file](../rust-toolchain.toml) and lockfiles ([Cargo](../Cargo.lock), [fuzz](../fuzz/Cargo.lock), [uv](../uv.lock)) record build inputs.
The distribution images are intentionally rolling ([packaging details](packaging.md#release-artifacts-release-packagesyml)); [vcpkg.json](../vcpkg.json) has no builtin baseline.
The [release `SHA256SUMS`](packaging.md#release-artifacts-release-packagesyml) verifies artifact integrity against a trusted manifest; it does not establish publisher authenticity.

## Centralized assembly

Decodable engines are constructed in exactly one place, `runtime`.
It assembles the system tables, the unigram model, λ, a persistent or transient user store, the addons and the punctuation.
`editor`, the C crates and future adapters consume that assembly.
Nothing else assembles equivalents independently.
This prevents native and C-ABI paths from silently diverging.

`runtime` connects the system and user models to the engine.
Its deliberate pinned algorithms are:

- The user-count overlay feed.
  The arithmetic lives in `data`'s `*_with_user_delta` methods.
  Gate 2 merges whole rows through `load_merged_row` over `dictionary::model::MergedGram`.
- Suggestion row order through `editor::runtime::merge_suggestion_rows`.
  `Session::guess_predicted` (`src/editor/predict.rs`) consumes it.

Each algorithm's source cites the pin.

## Data path

There is one native reader set per backend.
`data` lazily reads the pinyin and phrase DBMs, per-library `MemoryChunk` files, `bigram.db`, `punct.bin` and the addon DBM pair.
Each reader opens a handle and performs a point read.
Chunk files use mmap and checksums.
Nothing is scanned at open.

`table.conf` is read once through `dictionary::data::table_info`, the `input` scanner and `SystemTableInfo2::load`'s own calls.
Its rows determine which libraries exist, their filenames and which calls accept them.
Its header supplies λ and the versions used to check the user profile.
`runtime` opens the same system directory as `pinyin_init` for that backend.
libpinyin's own `gen_binary_files` → `import_interpolation` → `gen_unigram` sequence, which `oxpinyin-utils` provides under those names, produces it; the committed `fixtures/w3` sets are that sequence's output over the mini subset of the model.
The caller supplies the system directory to `Runtime`, which retains it.
A distribution layout is not auto-detected.

## Portability

The engine session API stays independent of frameworks.
It exposes parsing, candidate iteration, selection, training and reset operations.
Configuration and backend handles are injected as data; `runtime` owns storage paths.
Platform services and `cfg(target_os)` are not added to portable modules.
Frontends handle key dispatch and preedit display through the C API.
Sessions are instance-per-context and suitable for the TSF, IMK and ArkTS main-thread models.
See the [native Rust policy](findings/compatibility-policy.md#native-rust-implementation).

## Supported external interfaces

The [interface ruling](constitution.md#external-interfaces) sets the supported interfaces: the C APIs/ABIs and the pin-compatible tools, with every crate's Rust interface internal.
The ABI gate checks the exact export set and how a consumer releases each pointer the C ABI returns or writes to an out-parameter. It exercises borrowed pointers through their owner's lifetime. See the [allocator-pairing register](findings/abi-allocator-pairing.md).

## Configuration

The C adapters retain the typed session settings and apply live option words through the session's setters.
Neither libpinyin nor the engine has a settings store.
The engine has no configuration-file parser or layer merger.
Engine weights and language-model order are never user configuration.

## Decoder

The decoder uses a weighted SegmentGraph with index-based arenas, not references.
Current EdgeKind variants are Exact, Segmentation and Incomplete.
Fuzzy, Typo and Abbrev change output and are Stage 3 candidates behind an opt-in compile flag.
Its Rust API is internal and can change under the [interface ruling](constitution.md#external-interfaces).
The graph and decoder follow the pin's parsing and lookup rules ([parser SPEC](findings/parser-spec.md)).
