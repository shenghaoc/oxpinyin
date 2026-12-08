# Compatibility policy

Status: **policy**. A change to this document needs the maintainer's approval under the [contributor procedures](../../CONTRIBUTING.md#approval-conditions).

This document decides what oxpinyin may do differently from the pin, and what it may not.
The pin is libpinyin 2.11.92 at `074a2219`; [`tools/oracle/oracle-pin.txt`](../../tools/oracle/oracle-pin.txt) is authoritative.
The [source policy](../source-policy.md) decides how contributors work against the pin: reading its source, the method for each subsystem and the stages.
The [divergence register](upstream-divergences.md) lists each accepted difference and each outstanding upstream defect.

The [classification table](#classification-table) keeps the current disposition of every registered entry.

## Goal: a bug-for-bug drop-in

oxpinyin is a drop-in replacement.
Rename the built shared object to `libpinyin.so.15`, put it on the library path, and existing consumers work with the data already on the system.
The consumer is not ported and does not know about the change: the binary interface, the file formats and the observable behaviour are the same.
The drop-in claim applies on Linux.
On Windows and macOS the C ABI, product behaviour and file formats are the same, and differences that come from native platform facilities are platform-dependent ([platform scope](#platform-scope)).

The default build is a bug-for-bug libpinyin binary.
A Stage 3 departure is opt-in and off by default ([stage rules](../source-policy.md#stages)).

### Backends and user data

libpinyin is built on one of three backends, Berkeley DB, Kyoto Cabinet or tkrzw, selected by `--with-dbm`.
oxpinyin is built on one of the same three, selected by a cargo feature.
It handles that backend's system and user files natively, exactly as a libpinyin build on that backend does.

- There is no compatibility mode, no import or migration feature, and no reading of libpinyin's files as foreign data.
- A user directory carries between oxpinyin and libpinyin builds on the same backend, in both directions, because both use that backend's native files.
- A build on a different backend starts fresh, as libpinyin's own builds do: its tkrzw build cannot read its Berkeley DB user files. A fresh start there is not a divergence, and a user directory in another backend's format is outside the compared state.
- libpinyin's import and export calls are ordinary ABI calls, reproduced like every other call. They carry the user phrase dictionary but not the trained bigram, because the ABI has no bigram import.

The reference build is the pin's autoconf build.
A bare `./configure` selects Berkeley DB (`configure.ac:94` at `074a2219`).
oxpinyin's default backend and the differential reference cell are tkrzw, because tkrzw is maintained upstream and Berkeley DB and Kyoto Cabinet are not.
Every crate that selects a store backend has `default = ["tkrzw"]`, and `tools/oracle/build.py` defaults to `--dbm tkrzw`.
Berkeley DB and Kyoto Cabinet are non-default backends with full drop-in compatibility.
Parity coverage includes all three cells.

A change of the default backend changes the backend family of a from-source build that takes the default: `user.conf`'s `database format` line changes, and a profile written by the earlier default is non-conforming and wiped on open, as libpinyin does across its own backend changes.
Released packages select their backend explicitly and are not affected.

The drop-in version follows the pin: 2.11.92, from `libpinyin_tag` in `tools/oracle/oracle-pin.txt`.

### The default is the pin

oxpinyin reproduces the pin.
A difference is not a design choice where the Rust is nicer.
It is permitted only when one of these applies:

- class (a) or (b) ([exception classes](#exception-classes));
- the [internal-language-artefact rule](#internal-language-artefacts);
- [platform-dependent behaviour (platform scope)](#platform-scope);
- the [external API misuse ruling](#external-api-misuse);
- the [algorithm-precondition ruling](#algorithm-precondition-violations);
- a [standing maintainer ruling](#standing-maintainer-rulings).

Every other difference is a defect to revert.

## Scope

The scope is every exported symbol: all 79 `pinyin_*` symbols in `libpinyin.ver` and all 52 `zhuyin_*` symbols in `libzhuyin.ver`, the same sets the pin exports.
No symbol is in or out of scope because of which consumer calls it.
[`editor.md`](../design/editor.md#c-glue) is the reference for the exported set and the signatures.

A consumer's call sites are evidence that a behaviour is reachable in practice, for example ibus-libpinyin 1.16.5's default sort word (`PYPConfig.cc:151`).
They never define, count or limit the work.
Dead code in a consumer is not a call site.
"No consumer calls it" can set a priority; it is never an exception.

The `errno` that a successful call leaves behind is outside the compatibility goal, unless the API gives it a meaning.
This is a scope choice, not an exception class: it widens no class and registers no row.

A `user.bin` that the pin did not write through its API, with duplicate key runs, is out of scope except that oxpinyin never panics on it.
oxpinyin loads, reads, exports and saves such a file without a panic; which duplicate entry survives is not specified.

## External interfaces

The [constitution](../constitution.md#external-interfaces) states the full rule.
The C APIs and ABIs are bug-for-bug compatible with the pin. The `oxpinyin` Rust API is supported and pre-1.0: a 0.x minor release can change it incompatibly, and the change updates its in-tree callers.
A Rust-interface constraint is never a reason to diverge and never an exception class.
Where a register entry calls a Rust signature change an "engine interface change" or an "approved interface change", the change needs no maintainer approval under the [approval conditions](../../CONTRIBUTING.md#approval-conditions).
No document is frozen; the [approval conditions](../../CONTRIBUTING.md#approval-conditions) state when a SPEC is corrected.
Approved compatibility decisions bind, and captured oracle observations remain verification evidence under their pin rules.

## Decision order

Every proposed difference is decided in this order.
The first limb that matches decides.
Product behaviour on valid input is the default.

```mermaid
flowchart TD
    D[Proposed difference] --> L1{"Limb 1, contract: does it change the C ABI or its layout,<br/>ownership, exported symbols, on-disk formats or data ownership?"}
    L1 -- yes --> R1[Defect to revert]
    L1 -- no --> L2{"Limb 2: does it meet<br/>class (a) or (b)?"}
    L2 -- yes --> C2["Classify it in that class;<br/>it meets the class's obligations"]
    L2 -- no --> L3{"Limb 3: external I/O,<br/>or an internal language artefact?"}
    L3 -- "external I/O on Linux" --> C3a["Use the pin's call<br/>(external I/O)"]
    L3 -- "external I/O through a native facility on Windows or macOS" --> C3p["Platform-dependent behaviour<br/>(platform scope)"]
    L3 -- "language artefact" --> C3b["Do not reproduce it<br/>(internal language artefacts)"]
    L3 -- "neither, or other external I/O<br/>on Windows or macOS" --> L4{"Limb 4, product level: a ranking rule, a limit, a refusal,<br/>the meaning of an option, or a libpinyin logic defect<br/>that idiomatic Rust reproduces as written?"}
    L4 -- yes --> C4["Reproduce it bug for bug;<br/>a change needs a maintainer ruling or a Stage 3 feature"]
    L4 -- no --> R5[Limb 5: defect to revert]
```

Limb 3 is stated in [external I/O](#external-io), [platform scope](#platform-scope) and [internal language artefacts](#internal-language-artefacts).

**Preserved exactly.** The C ABI and its layout; ownership and lifetime, including real `GArray` and `g_free` conventions and every other GLib-owned structure or allocation; every exported symbol; the system and user file formats; data ownership; and observable product behaviour on valid input.
No exception changes these, except that valid-input behaviour can differ through an internal language artefact.

**Prior rulings stand.** No limb reverses an earlier maintainer ruling.
[`LC_NUMERIC` after init](#lc_numeric-after-init-row-39) stays bug-for-bug.
A product-level change or a conflict with a prior ruling needs the maintainer's approval under the [approval conditions](../../CONTRIBUTING.md#approval-conditions); it is not a judgement call.

## Exception classes

There are two exception classes, (a) and (b), and no others.
The internal-language-artefact rule, the external API misuse ruling, the algorithm-precondition ruling and the standing maintainer rulings are not classes.

No row may be classified (c) or (d).
Where the pin asserts or aborts, oxpinyin aborts ([failure behaviour](#failure-behaviour)), and every exported symbol and every option bit is in scope ([scope](#scope)).

### (a) Maths: platform-dependent floating-point accumulation

The pin's result is a pure function of `gfloat` values accumulated through a transcendental function such as `log`, and no fixed-point or integer form reproduces it.
Reproducing it would need the platform libm, which has no cross-platform bit-exactness guarantee.

The class is narrow.
Basic IEEE-754 operations (add, subtract, multiply, divide, compare) are bit-reproducible across platforms and are not covered.
`amplified_frequency` ((1−λ)·unigram/total·2²⁴) uses basic operations only and is ported exactly.
A float in the call graph does not make an entry class (a); a transcendental function in the accumulation does.
Example: the n-best trellis (`phonetic_lookup.h:663,692`) adds `log(...)` into a `gfloat` at each step.

**Maths rule.** oxpinyin uses Rust's standard maths at full speed: `f64::ln`, `exp`, `powf` and every other `std` float method.
It never slows code to imitate glibc, libm, GLib `gfloat` or other C behaviour, and it never calls the reference implementation's libm for bit-exact parity.
A last-bit difference from the pin, or between hosts, that follows from Rust's maths is class (a): it is recorded and not chased.
Output stays deterministic on each host (constitution §6).
No specialised maths dependencies, such as SIMD crates, are added.

### (b) Memory safety: the pin's behaviour is undefined

The pin's observable behaviour is undefined behaviour, such as a use-after-free or an out-of-bounds read, and the Rust construction that replaces it cannot express the defect.
There is no safe Rust that reproduces it.

The class covers only cases where reproduction is structurally impossible.
Where the pin's undefined behaviour produces a stable, reproducible value that a safe construction can also produce, the case is not class (b).
Example: the bigram export iterator joins a pronunciation vector that it never NULL-terminates (`pinyin.cpp:844-850`, `:857-863`), a heap over-read (row 1).

A registered class (b) case that returns its prescribed result is `MATCH`.

## Failure behaviour

oxpinyin follows the pin row by row.
Where the pin aborts, the process ends with SIGABRT.
Where the pin answers, oxpinyin gives the same answer.
Where oxpinyin's outcome differs, the implementation changes.
No row is reclassified to avoid a change.
Class (b) prescribed results and the other outcomes that this document approves stay.
A row that fits neither case needs the maintainer's approval under the [approval conditions](../../CONTRIBUTING.md#approval-conditions).
For calls that the pin makes, the documented contract of the call governs, not one implementation of it.

**Reachable pin aborts.**

- A pin `assert` (including `check_result`, `include/pinyin_utils.h:27-31`) or `abort()` ends the process: abnormal termination, no return, SIGABRT on Unix.
- **A pin `abort()` stays `std::process::abort()`** in every crate, so that stderr stays as silent as the pin's. The rules below are for a pin `assert`.
- The reference build passes no `-DNDEBUG` (autoconf's default `-g -O2`), so every `assert` at the pin is an abort site.
- Before the process ends, oxpinyin does the pin's preceding observable work in the pin's order: files written, removed or renamed, and stderr bytes.
- **A pin `assert(cond)` is `assert!(cond, "the pin asserts at <pin file>:<line>")`** at the same point, in the library and in the C crates. The message names the pin site, so a test and a test harness can tell a pin assert from any other panic. Each public method whose own body holds one documents the condition — under `# Panics` in the library, under `# Aborts` in the C crates. A caller does not restate a callee's condition: the C crates' rustdoc composes with the facade methods it names. Deeper paths need no section; the rule above already states that the process ends where the pin's does. rustdoc serves the repo — a C consumer's contract is `pinyin.h` and the pin. Where `clippy::panic_in_result_fn` reports such an `assert!`, the function has a scoped `#[expect(clippy::panic_in_result_fn, reason = "the pin asserts here")]`.
- **A path that has no pin counterpart and cannot happen** keeps `std::process::abort()`.
- **The shipped C libraries abort at the panic.** The release profile has `panic = "abort"`, so the panic ends the process at the site, with no unwinding and no destructor, as the pin's `assert` does. In a profile that unwinds (tests and profiling), the panic unwinds to the non-unwinding C ABI boundary and aborts there.
- **A Rust caller that unwinds writes nothing.** `Drop` for `Context<F>` does not finish the context while the thread is panicking. The drop of a database handle whose close writes to a file does not close it then: a Berkeley DB handle (`DB->close` writes the cached pages, with `DB_NOSYNC` too), a writable tkrzw `HashDBM` or `TreeDBM`, and a writable Kyoto Cabinet `HashDB` or `TreeDB`. The handle is left as the pin's `assert` leaves it. An in-memory database and a read-only file close as before, because that close writes nothing.
- **A C crate owns a check** when the Rust type of the library cannot hold the invalid C value, because the conversion from the C value is the check: a scheme value outside the enum, or a packed key from caller memory. A check moves into the library when a Rust caller can pass the same invalid value.
- **The tools call `std::process::abort()`** at the pin asserts that they own. An unhandled panic in a Rust tool ordinarily exits with status 101. `libc::abort()` is not used in a crate that forbids `unsafe`.

**Returned failures.** Where the pin returns failure (`FALSE` or `NULL`), the library returns `Err`, and the C crate returns the pin's failure result.
A pin `gboolean` that answers a question stays `bool`; a pin `FALSE` that fails becomes `Err`.
Where the pin reads out of bounds instead of aborting, and the register accepts the difference, the library returns `Err` and the C crate refuses the call.
A public method that can fail returns the error enum of its own operation. Each enum holds only failures that the pin reports by returning failure, and these registered refusals.

**Unreachable internal invariants.** Apart from the pin's asserts, a panic-producing assertion is permitted only where failure is proven unreachable under the applicable preconditions.
No abort or panic is introduced where the pin continues or returns an error.
Non-test crate roots deny `clippy::unwrap_used`, `clippy::expect_used`, `clippy::panic`, `clippy::panic_in_result_fn` and `clippy::unreachable`.
A permitted site uses the narrowest scoped `#[expect(..., reason = "...")]` and cites the established invariant that makes failure unreachable.
An `#[expect]` proves only that Clippy saw the construct; review establishes the invariant.

**The `assert` line.** The pin's `assert` writes glibc's `file:line: func: Assertion '…' failed.` before SIGABRT.
That text is compiler-generated and is not rebuilt.
At a failure point that panics, Rust's panic message takes its place: it names the pin site.
At a failure point in a tool, nothing is written.
At every `assert` site the different or missing line is `POLICY-ACCEPTED` and the SIGABRT status is `MATCH`.
At a pin `abort()` site neither side writes anything.

**Returned strings.** Where the pin allocates a string that the caller frees with `g_free` or `g_strfreev`, through `g_strdup`, `g_strdup_printf`, `g_strconcat`, `g_strjoinv` or `g_malloc`, oxpinyin calls that function with the pin's arguments, so an allocation failure aborts as the pin's does.
Where the pin converts with `g_ucs4_to_utf8`, a pure conversion, oxpinyin keeps its encoder and follows that call's contract: the bytes, or NULL on invalid input or allocation failure, with no warning and no abort.
Rust's internal `Vec` and `String` out-of-memory abort stays; its message differs from GLib's and is an internal language artefact.

Class (b) is unchanged by this section, including its sites that write a diagnostic.

## Native Rust implementation

oxpinyin is a native Rust implementation of libpinyin and libzhuyin, not an emulator of the pin.
It reproduces the pin's outward behaviour, at the C API and in persistent data, in idiomatic Rust.

<a id="internal-language-artefacts"></a>

### Internal language artefacts

Outside external I/O, the programming language is an implementation detail.
The behaviour is what a user, or a developer who calls the shared object, observes.
oxpinyin implements that behaviour in natural, efficient Rust.
Inefficient code is never written to imitate internal GLib, libc or C++ behaviour.

No code is written to reproduce a behaviour of another programming language or of a library written for one.
That includes C or C++ semantics (an integer-returning comparator, unsigned wrap-around, float-to-integer truncation, an integer width chosen for storage), GLib, glibc or another libc, libstdc++, and compiler or processor behaviour.
Effects of C or C++ object lifetime, pointer aliasing, or reading past a record inside a buffer are language artefacts on any input, including malformed input.
Where the pin aborts, oxpinyin aborts, even when an artefact causes the abort.
Where the pin aborts, ignores a status, or wraps a value of ABI- or format-prescribed width, oxpinyin does the same. It invents an outcome only where reproducing the pin would imitate a language mechanism.
A storage-width cut or wrap is reproduced where leaving it out would make oxpinyin refuse or abort where the pin continues.

**The test.** Would a language-neutral requirement for the behaviour mention it?
If not, it is a language artefact and is not reproduced.
If so, it is product behaviour, produced with idiomatic Rust (a byte scan, a raw comparison, `Vec<u8>` instead of `String`), never by emulating a GLib, libc or C++ mechanism.
A width or wrap that the C ABI or an on-disk format prescribes, or that is part of a domain algorithm such as a checksum or hash, is contract or product behaviour.
An operation's origin in C does not make every use of it an artefact.

Where idiomatic Rust gives the pin's result, which is the normal case, nothing more is needed.
Where the result differs only through a language artefact, on valid or malformed input:

1. Keep the Rust result.
2. Add one entry to the [divergence register](upstream-divergences.md), in the [entry form](upstream-divergences.md#purpose-and-entry-form) stated at its top.
3. Mark the cases that tell the two apart `POLICY-ACCEPTED`.

No approval is needed.
Writing Rust to imitate the artefact is forbidden.
Where it is not settled whether a difference is an artefact, idiomatic Rust is preferred and the difference is recorded.
The entry cites the pin and names the tests; one entry does not admit another by analogy.

The rule is not a licence to change product behaviour (decision-order limb 4).
"No frontend sees it" and "it is only a warning" are not reasons: diagnostics are part of the C contract.

### Host-dependent results

Where an external call's result depends on the host or its libc, oxpinyin calls the same native facility on that host; it does not substitute the reference image's libc.
Internal host-dependent results follow the language-artefact rule and are recorded as host-dependent.
Platform-independent logic must not differ, and output stays deterministic on each host (constitution §6).

**GLib versions** (maintainer ruling).
The tests can meet a behaviour difference between GLib versions.
When that difference is traced to GLib's own code, it is accepted.
It is not an oxpinyin defect, and it needs no new ruling.

### Crate placement

- External file, locale and tool I/O calls belong in `oxpinyin::dictionary::io`.
- DBM backend calls belong in `oxpinyin`.
- C ABI objects, ownership conventions, marshalling and boundary encodings belong in the C adapters: `oxpinyin-capi`, `oxzhuyin-capi` and `oxpinyin`.
- Core and engine code implement domain semantics in native Rust, even where those semantics are observable through the C interfaces.

Core and engine types carry only what the pin's pre-C operations need:

- the stored length read by `_compute_phrase_length`;
- the outward code points read by candidate comparison and deduplication, sentence concatenation, export and the token getters;
- the full stored words read by store and table maintenance.

General Rust conversions preserve all characters.
NUL-containing text becomes Stored, with the full declared character count and a first-zero outward cut.
Scalar is private, NUL-free text with no cached length or metadata bytes.
`phrase_text_bytes` is the explicit C-boundary encoder.

<a id="external-io"></a>

## External I/O and platform scope

### External I/O uses the pin's call

On Linux, every call across the program's edge, in the library and the tools and in both directions, is the pin's call:

- ISO C and POSIX calls go through the host C library, using the `libc` crate or `extern "C"` declarations.
- GLib calls go through the workspace's `glib-sys`.
- A function that neither crate binds is declared by hand.
- C++ streams are Rust `std::io` under the C++ contract; for example, `std::getline` is `BufRead::read_until(b'\n')`.

A Rust equivalent is allowed only when the source of both implementations proves identical observable results for every input.
If equivalence is not settled, use the pin's call.
The NOT EQUIVALENT and UNSETTLED verdicts in the external I/O boundary's [input](external-io-boundary.md#input-inventory) and [output](external-io-boundary.md#output-inventory) inventories stand.
The [external I/O boundary](external-io-boundary.md) lists the boundary stages.

**Macro checks.** Macros such as `assert`, `g_return_val_if_fail` and `G_STRFUNC` are not reproduced.
Their checks are plain Rust, which answers the pin's value or aborts where the pin aborts ([failure behaviour](#failure-behaviour)).
Their message text is not imitated; the stderr difference is a `POLICY-ACCEPTED` language artefact.
A macro that does work rather than check, such as `g_utf8_next_char`, is implemented from its documented contract ([g_utf8_next_char from a byte that leads no sequence](upstream-divergences.md#g_utf8_next_char-from-a-byte-that-leads-no-sequence)).
Where no call or behaviour has the same documented result, the case is reported and the maintainer decides it.

**What the call rule does not require.** It does not reproduce an undefined read or an abort in the pin's surrounding code.
Existing class (b) entries stand, including [Unterminated punctuation value over-read](upstream-divergences.md#unterminated-punctuation-value-over-read). The language-artefact entry [Punctuation values contain whole words](upstream-divergences.md#punctuation-values-contain-whole-words) also stands.
[`LC_NUMERIC` after init](#lc_numeric-after-init-row-39) stands.
Row 109's whole-file mapping call follows the pin, and its release follows the [external API misuse ruling](#external-api-misuse).
The `errno` scope choice ([scope](#scope)) does not excuse a different external I/O call.

**Drop-in tools.** On Linux, the tools are drop-in replacements for the pin's utilities, with the same binary names, options, help, messages, inputs and outputs.
K-mixture working models use the pin's backend DBM through `oxpinyin`.
The `scripts2/` Python build generators are outside this scope.

<a id="platform-scope"></a>

### Platform scope

The drop-in and pin-call rules bind Linux only.
libpinyin is developed and used on Linux.
On Windows and macOS, oxpinyin builds and is tested, and may use portable Rust abstractions, such as `memmap2` and `std::fs`, instead of the pin's calls.
A difference that comes from a platform's native facilities (file and mapping APIs, text mode, C runtime streams) is platform-dependent behaviour, recorded where known and tested where practical.

These must be the same on every platform: platform-independent product behaviour (ranking, parsing, training, data handling), safety, determinism, the C API and ABI with its symbol names and its ownership and lifetime rules, and the persistent file formats.
The [Rust/C++ interoperability ruling](#rust-cpp-interoperability) applies on every platform.

**Windows adaptation.** The Linux pin is the behavioural reference on every operating system.
Where the pin's Windows build differs because it does not handle a Windows platform caveat, such as code pages, narrow file-name APIs or missing `mmap`, oxpinyin produces the Linux pin's observable result with the native Windows facility.
This covers platform adaptation only; the pin's own logic, the C ABI and the persistent file formats do not change.

<a id="fundamental-os-differences"></a>

**Fundamental OS differences.** Where the operating system itself does not allow the pin's Linux behaviour, oxpinyin does not imitate it.
Example: on Windows, a file that is mapped, or open without delete sharing, cannot be deleted or replaced.
A test that depends on such behaviour is compiled only for the operating systems that provide it (`#[cfg]`), with a comment that names the facility.
It is not ignored or skipped, and no failure is injected in its place.

**Operating systems and CPU architectures** (maintainer ruling).
Behaviour differences between operating systems and CPU architectures are stable.
A test selects the expected result for each operating system and architecture with `#[cfg(target_os = …)]` or `#[cfg(target_arch = …)]`.
It does not skip or ignore the case.
[Fundamental OS differences](#fundamental-os-differences) covers a test that depends on a facility that an operating system does not provide.

<a id="rust-cpp-interoperability"></a>

## Rust/C++ interoperability

**Principle.** Compiler-checked boundaries make interface assumptions mechanically verifiable.
Prefer them to boundaries enforced only by comments.
This ruling rests on safety, maintainability and review load, not on performance.

**Rule.**

- A library with official or well-established Rust bindings is used through them, for example the `libc` crate and `glib-sys`.
- Otherwise, a C library binds with bindgen over its official C API.
- Otherwise, a C++ library binds with CXX over the concrete classes the pin uses.
- Hand-written C++ is permitted only as a semantic adapter for a native construct that CXX cannot express: a virtual callback subclass (`Visitor`, `RecordProcessor`), a pointer sentinel, or a status-versus-exception split. The adapter calls the library; it does not copy or emulate it.

CXX checks signatures, `Pin`, `UniquePtr` ownership and `unsafe` on raw pointer parameters.
It does not check the items below.
Each PR that touches one of them names the item, states the contract and gives the proof from the library source:

1. the safety claim of each function declared safe inside `unsafe extern "C++"`;
2. `Send` and `Sync` for a native object;
3. a cursor's or iterator's lifetime dependence on its database (`PhantomData<&'db Db>`; CXX does not infer it);
4. the validity and length of each pointer passed to or from a callback;
5. synchronise, close and destruction order, for each concrete class;
6. every pointer value that a library treats as a sentinel.

**Backends.**

| Backend | Binding |
| --- | --- |
| Berkeley DB | bindgen over the C API |
| tkrzw | CXX over the concrete classes the pin constructs: `TreeDBM`, `HashDBM`, `BabyDBM`, `TinyDBM` |
| Kyoto Cabinet | CXX over its concrete classes (`src/dictionary/store/kyotocabinet/bridge.rs`), with the semantic adapter `adapter.h`/`adapter.cc` |

The Kyoto Cabinet binding preserves the pin's native semantics.
A CXX function declared without `Result` terminates the process on a C++ exception, as the pin does; the bridge declares none with `Result`.

<a id="flexiblebigram-failed-attach"></a>

**`FlexibleBigram` failed attach.** The ordinary tables keep their object after a failed open.
`FlexibleBigram` differs by backend at the pin:

- tkrzw deletes the object when an open fails, for the first open without CREATE and for the CREATE retry ([flexible_ngram_tkrzwdb.h:128-158](https://github.com/shenghaoc/libpinyin/blob/074a2219c90feaf962d0d24f034514033ece5f99/src/storage/flexible_ngram_tkrzwdb.h#L128-L158)).
- Kyoto Cabinet keeps the object when the signature check fails and when the CREATE retry fails, and deletes it only when the open without CREATE fails ([flexible_ngram_kyotodb.h:129-180](https://github.com/shenghaoc/libpinyin/blob/074a2219c90feaf962d0d24f034514033ece5f99/src/storage/flexible_ngram_kyotodb.h#L129-L180)).
  After a failed CREATE retry, the pin ignores the walk failure and returns a successful empty result (`src/storage/flexible_ngram_kyotodb.h:262–272`). oxpinyin preserves that result under [decision-order limb 4](#decision-order) and releases the unopened object.
- Berkeley DB never deletes the handle: it keeps it after every failed open and after a failed signature check ([flexible_ngram_bdb.h:94-153](https://github.com/shenghaoc/libpinyin/blob/074a2219c90feaf962d0d24f034514033ece5f99/src/storage/flexible_ngram_bdb.h#L94-L153)), and `reset()` synchronises and closes it ([flexible_ngram_bdb.h:51-57](https://github.com/shenghaoc/libpinyin/blob/074a2219c90feaf962d0d24f034514033ece5f99/src/storage/flexible_ngram_bdb.h#L51-L57)). That is the pin's misuse of its handle, not a rule to keep or reuse a failed handle: oxpinyin closes each failed handle ([row 113](#bdb-failed-handles)).

**Exports.** The public symbol set and symbol versions do not depend on the binding.

**Performance.** The [source policy's controlling rule](../source-policy.md#controlling-rule) applies.
The 0.95–1.05 control band qualifies a comparison; it is not an acceptable regression threshold.
A regression found by source reading is reviewed against the compatibility gain; a percentage does not accept it.

## External API misuse

Where the pin calls an external library or system API incorrectly, by passing an argument that contradicts the pin's own state or the API's documented use, oxpinyin uses the API correctly and does not reproduce the consequence of the misuse.
Each case is added to the [divergence register](upstream-divergences.md) with its pin citation, and its affected cases are marked `POLICY-ACCEPTED`.
This covers external calls only.
A defect in the pin's own logic is still reproduced bug for bug unless a separate ruling says otherwise.

**Mapping lifetime (row 109).** `MemoryChunk::mmap` maps `file_size` bytes but does not keep that length.
`freemem` (`src/include/memory_chunk.h:72-78` at `074a2219`) passes `munmap` a length recomputed from the chunk, `header + capacity()`.
That length is short of the mapping when `guint32 data_len = file_size - header` wraps, so the rest of the mapping is never released.
oxpinyin uses the `memmap2` crate, whose `Drop` releases exactly what was mapped.
For every file whose size passes the pin's length check without wrapping, this is the pin's own `munmap(base, file_size)`.
`ManuallyDrop`, a hand-written `libc::munmap` and any other means of leaving part of a mapping behind are not used.

**Berkeley DB failed handles (row 113).** oxpinyin closes each Berkeley DB handle whose open failed; see [`FlexibleBigram` failed attach](#flexiblebigram-failed-attach) and [Berkeley DB handles whose open failed (policy row 113)](upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113).

## Algorithm-precondition violations

This ruling sits under the product-level limb of the decision order; it is not an exception class.
Its trigger is a reachable violation of a documented precondition of a library outside the libpinyin repository that the pin calls (the C and C++ standard libraries, GLib, Berkeley DB, Kyoto Cabinet, tkrzw), found during normal work.
It is not a mandate to search for violations.

The PR proposing a new repair must include both of these before approval:

- a mathematical demonstration of the violated precondition;
- evidence from accepted pin input that places those values in a single algorithm input range.

An arbitrary counterexample, or values collected from different ranges, does not register a site.
The absence of both comparator argument orders in an actual call trace does not refute a witness evaluated with the pin's comparator on that range.

Data structures and algorithms implemented inside the libpinyin repository are not a trigger; they are followed as written, however flawed.
The repair follows the intent that the source shows.
A semantic choice that the source does not settle needs an explicit maintainer ruling.
Each new site must meet both evidence requirements on its own; similarity to a registered site grants no exception.
Contract-valid but questionable or incorrect algorithms stay bug-for-bug.
Core-language undefined behaviour stays under classes (a) and (b); this rule is not a general undefined-behaviour exception.
The C ABI and layout, ownership and lifetime, exported symbols, system and user file formats and data ownership never change under this rule.

### Registered sites

The register entries are [Pinyin trellis adjusted cost — S1/S2 repair](upstream-divergences.md#pinyin-trellis-adjusted-cost--s1s2-repair) and [Pinyin tail sort — S3 repair](upstream-divergences.md#pinyin-tail-sort--s3-repair).
These are the only registered sites:

| Site | Pin source at `074a2219` | Contract violated |
| --- | --- | --- |
| S1 beam selection | `src/lookup/phonetic_lookup.h:770–771`, `get_top_results<2>(32, ...)` | C++ `[alg.sorting.general]` strict weak ordering for the standard heap algorithms |
| S2 final-tail selection | `src/lookup/phonetic_lookup.h:331–335`, `get_top_results<2>(3, ...)` | The same strict weak ordering requirement |
| S3 tail sort | `src/lookup/phonetic_lookup.h:337`, `g_ptr_array_sort` | GLib's qsort-style comparator contract; C11 §7.22.5 paragraph 4, consistent total ordering |

### S1 and S2: one ordered adjusted score

The enabled `#if 1` branch and its "allow longer sentence" comment (`src/lookup/phonetic_lookup.h:65–90`) establish the margin intent.
`LONG_SENTENCE_PENALTY` is `log(1.2f)` (`src/lookup/phonetic_lookup.h:39`).
For adjacent lengths, the longer sentence wins if its possibility advantage exceeds that margin.
For an additive score `poss − f(L)`, equivalence at the threshold requires `f(L+1) − f(L) = ln(1.2)`, so, up to a common constant:

`S = poss − L · ln(1.2)`; a higher S ranks first.

The approved float form is `S = poss - (L as f32) * P`, with `P = 1.2_f32.ln()`.
The product and the subtraction each round in f32, with no widening and no `mul_add`.
A last-bit difference of `P` on another host is class (a).

Order scores as +∞, finite values descending, −∞, then NaN.
Signed zeros are equal and all NaNs tie.
This special-cost ordering applies to every reachable special value, including negative-infinity scores at λ = 1, where `unigram_lambda = 1 − λ = 0` makes the unigram step `log(0)`.

Selection uses the total key `(ordered S, batch_position)`, with the earlier batch position first on equal S.
`trellis_node<2>::eval_item` uses the same `trellis_value_less_than<2>` for `push_heap` and `pop_heap` through `trellis_value_comp<2>` (`src/lookup/phonetic_lookup_heap.h:25–28,65–76`), so the repair applies to those heap calls by construction.
The node's two-slot admission comparison uses ordered S alone and rejects a tying newcomer; a selection batch position must not leak into that rule.

This repair deliberately changes pairs two or more characters apart: a longer sentence wins when the probability ratio exceeds `1.2^d` for a length gap d, instead of the pin's unconditional preference for the shorter sentence.
The approved score and tie rules settle that choice; they do not authorise another ranking redesign.
Intentional differences under this ruling are reported as `POLICY-ACCEPTED`, not `MATCH`; [Pinyin trellis adjusted cost — S1/S2 repair](upstream-divergences.md#pinyin-trellis-adjusted-cost--s1s2-repair) records them.

### S3: stable descending possibility

`trellis_value_compare` says "in descending order" and compares only `m_poss` (`src/lookup/phonetic_lookup.h:174–178`).
The repair is a stable sort by `m_poss` descending, with no integer truncation.
Its criterion is `m_poss`, not the adjusted S.
Equal possibilities keep their input order.
The repaired comparator uses the special-cost ordering above, with NaN last.

### Retained defect and open question

The two-slot trellis node evicts its best resident ([upstream defect 12](upstream-defects.md#12-the-two-slot-trellis-node-evicts-its-best-resident)).
That is a contract-valid logic defect, not this rule's trigger.
It is preserved bug for bug; a fix needs a separate maintainer ruling or Stage 3.

Whether to reject λ outside `[0, 1]` is an open question; its remedy needs an explicit maintainer ruling.

### No ported external-library internals

oxpinyin implements libpinyin's own algorithms.
It does not transcribe the internal algorithms of GLib, libstdc++, libc++, glibc or another external library to preserve that implementation's comparison schedule, probe sequence or other detail.

- **What to use instead.** The Rust standard-library API with the corresponding documented semantics is used. Necessary representation adapters and libpinyin-specific product logic stay ordinary Rust code. A new dependency needs maintainer approval; this ruling authorises none.
- **Exact results within the preconditions.** Where the pin uses a library routine within its documented preconditions, the Rust replacement reproduces its result exactly, with the arguments (predicate, comparator, key, tie-break) chosen to do so. Only results that depend on a violated precondition may differ, and each such difference is recorded as `POLICY-ACCEPTED`.
- **What stays.** libpinyin's product rules, ranking keys, limits, C ABI, ownership and persistent formats stay, except for departures recorded under this ruling or another ruling.
- **Ordering requirements.** Sort and selection comparisons provide a consistent ordering, with explicit special-value and tie treatment where necessary. `partition_point` predicates are partitioned on valid data. Malformed stored data is not silently sorted or cleaned to force that condition; the resulting difference is recorded, and memory safety and the existing refusal rules stay.
- **Scope.** ABI-prescribed encodings are boundary code, not external-algorithm ports. This ruling does not authorise a search for unrelated upstream defects.

Specific rules:

- **Candidate frequency.** libpinyin's frequency comparator is reproduced with Rust's wrapping arithmetic. Stable `std` sorting uses `rhs.wrapping_sub(lhs) as i32` only after proving that every frequency tie group under the preceding key fields has a consistent order; antipodal pairs count as cycles. A cyclic group uses a defined, stable, numeric-descending fallback. Only lists on which the comparator is cyclic may differ. A list whose frequencies pass `gint`'s maximum in a consistent group must `MATCH` and is not registered as a difference; `conversion::candidate::tests::frequency_sort_guards_each_leading_key_group_and_preserves_ties` (`oxpinyin`) and `predict::tests::predicted_sort_is_stable_and_uses_wrapping_frequency_after_length` (`oxpinyin-capi`) hold that order, and `guess_predict::a_prediction_list_past_gint_max_keeps_the_wrapping_order` (`oxpinyin-capi`) holds it for a prediction list at the C boundary. [Candidate sorting guards the wrapping frequency order](upstream-divergences.md#candidate-sorting-guards-the-wrapping-frequency-order) holds the proof and the tests.
- **Zhuyin selection** stays length-first. At equal length it uses descending raw score, with NaN last and signed zeros equal, then the earlier batch position. Its single-slot admission rule is unchanged ([Zhuyin selection uses length, raw score and input order](upstream-divergences.md#zhuyin-selection-uses-length-raw-score-and-input-order)).
- **Pinyin's two-slot node** keeps front eviction and physical-slot semantics.

The [external-library inventory](glib-libc-inventory.md) lists the executable copies of external-library algorithms that this ruling removes, and their replacements.

## Standing maintainer rulings

Each ruling below admits only the difference it names, and no other difference by analogy.
No registered standing divergence outside these rulings and the classes is live.

### Key positions past byte 65535

Key positions past byte 65535 reach the C getters wrapped mod 2^16, as `ChewingKeyRest`'s `guint16` fields hold them at the pin; this is contract (limb 1).
The pin's placement of keys at the wrapped begin, a 65536-column ring matrix, is waived.
Candidate bounds (`m_begin`, `m_end`, `guint16` at `pinyin.cpp:103-104` and `zhuyin.cpp:83-84`) are stored and answered at the same width, and a choose reads them against the real-offset columns under the same waiver (maintainer ruling 2026-11-15).
See [Key positions past byte 65535](upstream-divergences.md#key-positions-past-byte-65535).

### `LC_NUMERIC` after init (row 39)

The pin leaves the process `LC_NUMERIC` at `"C"` after `pinyin_init` and `zhuyin_init` ([upstream defect 6](upstream-defects.md#6-pinyin_init-leaves-the-process-lc_numeric-at-c)).
oxpinyin reproduces this bug for bug.
A reversal needs a new human ruling.

<a id="unloaded-token-pronunciation-cache"></a>

### Unloaded-token pronunciation cache (row 118)

For an unloaded token in training, oxpinyin skips the pronunciation step and writes into no item.
Bigram training, the constraint walk, the modified flag and the `true` result stay the pin's.
This is an approved difference, including the defined stale-cache write; it does not authorise a departure for any other missing-item path.

At the pin, after a failed `get_phrase_item`, `train_result3` applies the pronunciation helper to `m_cached_phrase_item` (`phonetic_lookup.h:924-929`).
The cache belongs to the context's one `PhoneticLookup`, which every instance of that context shares (`pinyin.cpp:39-75,406-409`; `zhuyin.cpp:34-62,348-351`; member `phonetic_lookup.h:523`).
Every successful trellis fetch replaces it, including candidates that the decoder later rejects (`phonetic_lookup.h:646,674`), so the written item depends on hidden fetch history.
If the cached item belongs to the library just unloaded, unload frees its bytes without clearing the cache (`phrase_index.cpp:261-268`), and the later read and possible write are a use-after-free (`phonetic_key_matrix.cpp:603-620`, `phrase_index.cpp:114-140`).

The defined witness is this.
Library 1 holds 甲 and library 2 holds 乙, both pronounced ba1 with pronunciation count 10.
A session chooses 乙 and guesses its sentence, unloads library 2, then guesses ba1 on another instance of the same context.
Training the first instance makes the pin write 甲's pronunciation count from 10 to 79, saved in `gb_char.dbin`, while its unigram stays 100; oxpinyin leaves the count at 10.
The zhuyin facade shares the implementation.
The difference is `POLICY-ACCEPTED`, never `MATCH`.
`dictionary::user::store_libpinyin::tests::unloaded_training_keeps_bigram_but_never_materializes_an_item` (`oxpinyin`) holds oxpinyin's side under the rules of both facades: training an unloaded token reads no reading and writes into no item.
`training::training_an_unloaded_token_answers_true` (`oxpinyin-capi`) runs this witness through the C entries and holds the `true` answer of the training.

<a id="sentence-start-bigram-caching"></a>

### Sentence-start system bigram reads

Read the system bigram through its attached DBM handle on every load, including `sentence_start`.
Do not keep a sentence-start value between loads.

The pin loads the system and user grams before merging them (`src/lookup/phonetic_lookup.h:588-599`, `src/pinyin.cpp:2210-2215`, `src/zhuyin.cpp:1483-1487` at `074a2219`).
Each system load calls the selected DBM: BDB `get` (`src/storage/ngram_bdb.cpp:140`), Kyoto Cabinet `check` then `get` (`src/storage/ngram_kyotodb.cpp:131,138-139`), or tkrzw `Get` (`src/storage/ngram_tkrzwdb.cpp:111`).
Keep the same attachment until context destruction (`src/pinyin.cpp:394-396,1208`; `src/zhuyin.cpp:336-338,747`).
Follow each read's result; a previous successful read does not suppress a later miss or failure.

### Fresh `UserTableInfo` with zero versions

The pin's `test_table_info` loads `../../data/table.conf`, prints its tables, constructs a fresh `UserTableInfo`, then calls `is_conform` before `make_conform` (`tests/storage/test_table_info.cpp:56-90`).
The constructor initialises both versions and the open counter but leaves `m_table_database_format_type` uninitialised (`src/storage/table_info.cpp:313-317`; layout `table_info.h:97-102`).
When both system versions are zero, the comparisons at `src/storage/table_info.cpp:399-404` reach the first undefined read at `:406`.
The tkrzw constructor disassembly writes zero at offsets 0 and 12 and leaves offset 8 unwritten; `is_conform+0x18` reads that offset.
A nonzero version returns before that read.

This is class (b).
oxpinyin's fresh format is `None`, and `UserTableInfo::is_conform` answers `false`.
The driver then continues through make-conform, save to `/tmp/user.conf` and load (`test_table_info.cpp:89-96`; `table_info.cpp:325-419`).
`dictionary::data::user_files::tests::a_fresh_zero_version_marker_requires_conformance` (`oxpinyin`) holds this source-format-independent check; the difference is `POLICY-ACCEPTED`, never `MATCH`.
The pin is not run for it: the expectation is the source-derived result, not a recorded pin observation.

### Class (b) tool cases with source-derived expectations

These utility cases are class (b).
The pin is not run for them; each expectation is oxpinyin's prescribed result, derived from the pin's source:

- `table_guards::overlong_chewing_query_keeps_the_previous_result` in the REPL (row 116).

The comments in `repl/tests/it` and `utils/src/storage/gen_binary_files/tests.rs` cite the pin sources.

## The E2E I/O compatibility rule

> For every exported symbol, given the same inputs and state, oxpinyin returns byte-identical outputs to the pin, except where class (a) or (b), or a recorded internal language artefact or ruling in this document, explicitly applies.

Output is the whole observable surface, not only the scalar return: the return status, the out-parameters and the data they point to, written lengths, and every state transition on the handle.
State includes the on-disk user state of a same-backend user directory.

Exporting a symbol that returns a wrong value is worse than not exporting it: the consumer gets a silent wrong answer instead of a link error.
A stub that returns `false` is not compliance; it is a defect.
The version script decides which symbols exist; this rule decides what they do.

**Corollary.** If implementing a symbol correctly needs an engine change, that engine change is mandatory.
The engine serves the ABI.

**Verification.** Every exported symbol needs a differential probe that drives it with the same input on both libraries and checks the whole observable surface.
A case that this policy admits holds its declared disposition instead: `POLICY-ACCEPTED` for a registered difference, `HOST-DEPENDENT` where registered, or a class (b) declaration.
A symbol with no probe is unverified, not compliant; closing that gap is work.
The probe runs on all three backend cells, tkrzw, bdb and kc, against the pin built for the same cell.

**Evidence standard.** A finding (a divergence, a closure or a class) rests on code plus data: the citation of both sides' code at named revisions, and the input and output needed to see the difference.
Logs are not evidence.
A run log or a local working file may point to where the data came from; it never stands in for the data.

## Dispositions and register entries

The differential dispositions are:

- **`MATCH`**: identical observations on both sides for an ordinary case. A registered class (b) case is compared with its declared semantics, so a pin crash against oxpinyin's prescribed result is `MATCH`.
- **`DIFFER`**: a difference with no current register entry. It is a defect until it is classified.
- **`POLICY-ACCEPTED`**: a non-`MATCH` that a current register entry admits. The case keeps its pin and subject observations. The case is removed only when its ruling is withdrawn. It is never renamed `MATCH` or counted as an exact match. It passes when both sides behave as its entry specifies, and it is reported separately from exact matches.
- **`HOST-DEPENDENT`**: the disposition of the host-libc `%f` cases (row 78). The scanner uses the pin's call under the [external I/O rule](#external-io).
- **`SKIP`**, **`INVALID`** and **`TIMEOUT`**: the case produced no comparable verdict.

When a disposition changes, the case keeps its observations and gains the register entry's heading.

**Register entries.** Every difference from the pin, under any class or ruling, is one entry in the [divergence register](upstream-divergences.md), in the [entry form](upstream-divergences.md#purpose-and-entry-form) stated at its top.
No difference has a record file of its own.
The entry gives the pin's behaviour with its cite, oxpinyin's behaviour, the decision and its reason, any rejected alternative, and the tests; the tests that hold oxpinyin's side name the entry.
A new entry carries a `POLICY-ACCEPTED` case.

**tkrzw HashDBM clock field.** A tkrzw HashDBM file that a reproduced SIGABRT leaves unclosed holds a clock timestamp in zero-based bytes 48-55, the `META_OFFSET_TIMESTAMP` field.
A comparison normalises those eight bytes only, for named cases only, and only when the observation ends in SIGABRT.
A later case on the same path names its files.
Every other byte and file is compared exactly, and equal observations stay `MATCH`; this is not a `POLICY-ACCEPTED` difference.
A saved user-bigram comparison may differ in the same eight bytes and nowhere else, and its bucket-chain order must match.
These programs call `WriteStore::set_raw` for a plain native write. The store has no transaction seam: each write is one native call, as the pin's own are.

## What is not an exception

These statements do not justify a difference:

- **"The Rust is cleaner."** Internal structure may differ (source policy); externally observable behaviour may not.
- **"The pin's behaviour is meaningless."** Meaningless behaviour is still product behaviour.
- **"No frontend does that."** At most a reason to schedule a port later, never to skip it ([scope](#scope)).
- **"A float is involved."** Not class (a) unless a transcendental function is in the accumulation. A difference that comes from Rust's standard maths is class (a): it is recorded and not chased.
- **"It is only GLib, glibc or C++."** The [decision order](#decision-order) decides: an artefact is not reproduced, and a product-level change needs a ruling (limb 4).
- **"It only affects malformed input."** Necessary, not sufficient: the path is traced end to end, the C contract is preserved, and the register entry names the case and its controls.
- **"It is only a warning."** Diagnostics are observable. A changed diagnostic needs its own register entry and a reason.

<a id="classification-table"></a>

## Classification table

The table classifies current compatibility entries.
Each row keeps its identifier; code, tests and register entries cite rows by number.

Dispositions:

- **pin behaviour reproduced**: oxpinyin reproduces the pin, including an assert or abort ([failure behaviour](#failure-behaviour)).
- **(a)**, **(b)**: an [exception class](#exception-classes).
- **no ABI divergence**: the entry describes no difference at the C ABI.
- **HOST-DEPENDENT**: the reference and subject use the same external call on hosts whose results can differ.
- **POLICY-ACCEPTED**: a difference that a current register entry or ruling admits; the kind follows in brackets.
- **IMPLEMENTED**: the ruled behaviour is in place; the row names any residual.

A row with more than one arm states each arm and the condition that selects it.
The Register column links the [divergence register](upstream-divergences.md) entry that holds the row's pin behaviour, oxpinyin behaviour, cites and tests. A row with no register entry describes no C ABI difference, and its note says why. A row that rests on a ruling names it.

| # | Entry | Disposition | Register |
| --- | --- | --- | --- |
| 1 | Bigram export iterator's pinyin buffer | **(b)** | [Register entry](upstream-divergences.md#bigram-export-iterators-pinyin-buffer) |
| 2 | Public bigram export is a rendering surface | **no ABI divergence** | — The C ABI reproduces the rendering. |
| 4 | Tone digit on an initial-only key aborts the phrase search | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 5a | Scheme setters — double `CUSTOMIZED` (30) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 5c | Scheme setters — zhuyin `STANDARD_DVORAK` (7) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 5d | Scheme setters — zhuyin / full-pinyin out-of-enum | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 6 | Constraint-aware train without the consistency assert | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 10 | `pinyin_get_sentence` asserts a past-the-rows index | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 11 | Real-table sentence float accumulation | **(a)** for the demonstrated std-math precision differences | [Register entry](upstream-divergences.md#real-table-sentence-float-accumulation-policy-row-11-class-a) |
| 14 | Cursor helpers' `_check_offset` aborts answer `false` | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 18 | The pinyin index DBMs carry uninitialized struct padding | **(b)** | [Register entry](upstream-divergences.md#the-pinyin-index-dbms-carry-uninitialized-struct-padding) |
| 19 | `pinyin_get_character_offset`'s recursion asserts answer `false` | **pin behaviour reproduced** for the asserts; **(b)** for the unbounded `cached_tokens` read | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced); [Register entry](upstream-divergences.md#pinyin_get_character_offset-reads-cached_tokens-past-its-terminator-policy-row-19-class-b) (the (b) arm) |
| 21 | The single-key surface aborts the pin where oxpinyin answers `false` | **pin behaviour reproduced** for the asserts; **(b)** for the empty-input over-reads | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced); [Register entry](upstream-divergences.md#empty-single-key-input-under-use_tone-policy-row-21-class-b) (the (b) arm) |
| 23 | Sanitizer scope on the tkrzw shim CI · native data-file naming · R1 measured on the compat paths | **no ABI divergence** | — Not behaviour entries: a CI-instrumentation note, a file-naming decision ([installed-naming.md](installed-naming.md)) and a measurement of removed code. |
| 29 | zhuyin `FORCE_TONE` / `ZHUYIN_INCOMPLETE` default | **no ABI divergence** | — `CapiContext::try_open` seeds the pin's `USE_TONE \| FORCE_TONE`; kept as analysis for a future consumer. |
| 31 | redb write-side emptiness probe creates the table it probes | **no ABI divergence** | — A redb API constraint of a removed backend; the row keeps its identifier. |
| 38 | `pinyin_train` requested n-best row and both facades' empty-result gate | **pin behaviour reproduced** for an index past the results | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 41 | NULL pointer arguments across 68 exports | **(b)** | [Register entry](upstream-divergences.md#null-pointer-arguments-the-pin-dereferences-oxpinyin-null-guards-policy-row-41) |
| 42 | A guess on an instance whose context was finalised | **(b)** | [Register entry](upstream-divergences.md#a-guess-on-an-instance-whose-context-was-finalised-policy-row-42) |
| 43 | Zhuyin import into library index 16 | **(b)** | [Register entry](upstream-divergences.md#zhuyin-import-into-library-index-16-policy-row-43) |
| 44 | Unknown `database format:` in `user.conf` aborts the pin | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 45 | `pinyin_choose_candidate` under `SORT_WITHOUT_SENTENCE_CANDIDATE` with a nonzero offset | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 51 | `pinyin_token_get_nth_pronunciation` keys past the last reading | **(b)** | [Register entry](upstream-divergences.md#pinyin_token_get_nth_pronunciation-past-the-last-reading-policy-row-51) |
| 59 | Session input cap against the pin's `gint16` steps | **POLICY-ACCEPTED** (language artefact) | [16-bit steps](upstream-divergences.md#the-full-pinyin-parses-16-bit-steps); [graph limit](upstream-divergences.md#input-longer-than-the-segment-graph) |
| 60 | `pinyin_alloc_instance` on a finalised context | **(b)** | [Register entry](upstream-divergences.md#pinyin_alloc_instance-on-a-finalised-context-policy-row-60) |
| 61 | Facade unigram total wraps as `guint32`; a zero total asserts | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 62 | Library-index and export-iterator asserts | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 63 | Key accessors on an empty matrix; double aux text cut three bytes in | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 64 | Candidate-type asserts on choose, n-best index and remove | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 66 | Zhuyin twins and offset probes past the matrix, with pinyin siblings | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 70 | `zhuyin_token_get_nth_pronunciation` keys past the last reading | **(b)** | [Register entry](upstream-divergences.md#zhuyin_token_get_nth_pronunciation-past-the-last-reading-policy-row-70) |
| 74 | Import with five existing same-text tokens | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 75 | `pinyin_bigram_iterator_get_next_phrase` after a walk that ends on a real predecessor | **(b)** | [Register entry](upstream-divergences.md#pinyin_bigram_iterator_get_next_phrase-after-a-walk-that-ends-on-a-real-predecessor-policy-row-75) |
| 76 | `mmap %s failed!` and the empty chunk the pin dies on | **(b)** for the read through the empty chunk | [Register entry](upstream-divergences.md#mmap-s-failed-a-system-library-the-pin-cannot-map-and-the-empty-chunk-it-dies-on-policy-row-76) |
| 77 | Chunk header write failure during save (`memory_chunk.h:543`/`:547`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 78 | Host-libc `%f` in `table.conf` | **HOST-DEPENDENT** | [Register entry](upstream-divergences.md#tableconf-follows-its-rows-malformed-ones-fail-the-triggering-call-policy-rows-78-79-80-and-83). Basis: [host scanner versions](glib-libc-inventory.md#host-scanner-versions). |
| 79 | Malformed `table.conf` aborts the pin | **pin behaviour reproduced** for stated failure sites; **POLICY-ACCEPTED** for scan-buffer reuse | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced); [scan-buffer reuse](upstream-divergences.md#assigned-configuration-values-policy-row-79); [`table.conf` rows](upstream-divergences.md#tableconf-follows-its-rows-malformed-ones-fail-the-triggering-call-policy-rows-78-79-80-and-83) |
| 80 | Missing `table.conf` header line; candidates over an unreadable item | **(b)** | [Register entry](upstream-divergences.md#tableconf-follows-its-rows-malformed-ones-fail-the-triggering-call-policy-rows-78-79-80-and-83) |
| 81 | `pinyin_remove_user_candidate` on a phrase missing from a user table (`pinyin.cpp:3743`/`:3750`/`:3759`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 82 | Training after a re-parse shortened the input (`phonetic_key_matrix.cpp:661`/`:663`/`:664`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 83 | `lambda parameter:` outside `[0, 1]` | **(b)**, **POLICY-ACCEPTED**, for the out-of-range candidate-frequency store | [Register entry](upstream-divergences.md#tableconf-follows-its-rows-malformed-ones-fail-the-triggering-call-policy-rows-78-79-80-and-83) |
| 84 | Over-long user chewing index key in `mask_out` and the longer-candidate walk (`chewing_large_table2_bdb.cpp:529`/`:282`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 85 | System or user bigram value shorter than a `guint32` `total_freq` (`memory_chunk.h:390`) | **pin behaviour reproduced**; **POLICY-ACCEPTED** (language artefact) for training over an unpartitioned gram | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced); [unpartitioned-gram training](upstream-divergences.md#stored-gram-partitions-training). The [no-ported-internals ruling](#no-ported-external-library-internals) applies. |
| 86 | `user_bigram.db` key that is not a `phrase_token_t` (`ngram_bdb.cpp:199`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 87 | `user_bigram.db` gram whose items do not cover its total, masked to nothing (`ngram.cpp:70`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 88 | `user_bigram.db` gram with no items and a residual total (`ngram.cpp:70`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 89 | Duplicate same-library token aborts `zhuyin_iterator_add_phrase` (`zhuyin.cpp:440`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 90 | Phrase-index item text mismatch aborts `zhuyin_iterator_add_phrase` (`zhuyin.cpp:457`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 91 | Non-null-token `MODIFY_HEADER` in a user `.dbin` (`phrase_index_logger.h:202`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 92 | More than one `MODIFY_HEADER` in a user `.dbin` aborts `mask_out` only (`phrase_index.cpp:745`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 93 | Pinyin import phrase-table asserts (`pinyin.cpp:554`, `:568`, `:571`) | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 94 | User chewing index key with no whole word aborts `mask_out` | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 95 | Over-long system `pinyin_index.bin` key aborts `search_suggestion` | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 96 | System library that is a directory aborts `MemoryChunk::mmap` | **pin behaviour reproduced** (the pin site depends on the directory's reported size) | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 97 | Surviving ADD or kept REMOVE in a masked system `.dbin` aborts `mask_out` | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 98 | Partial `SingleGramItem` tail read past the value | **(b)** | [Register entry](upstream-divergences.md#bigram-export-iterator-reads-past-a-partial-user-gram-item-policy-row-98-class-b) |
| 100 | Training on a user-bigram value with a partial item | **(b)** | [Register entry](upstream-divergences.md#training-on-a-malformed-user-gram-value-reads-past-a-partial-item-policy-row-100-class-b) |
| 101 | Partial phrase-table token tail | **(b)** | [Register entry](upstream-divergences.md#a-partial-phrase-table-token-tail-cannot-terminate-the-entry-walk-policy-row-101-class-b) |
| 102 | Candidate walk over an item a library reload dropped | **(b)** | [Register entry](upstream-divergences.md#a-reloaded-librarys-dropped-item-stays-in-the-user-index-tables-and-a-candidate-walk-dereferences-it-policy-row-102-class-b) |
| 103 | User store refusing the write of a library unload or reload | **pin behaviour reproduced** | [Register entry](upstream-divergences.md#a-library-unload-or-reload-writes-nothing-to-the-user-store-policy-row-103) |
| 104 | Zhuyin import after a reload dropped the item aborts at `zhuyin.cpp:454` | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 105 | Second `pinyin_fini` / `zhuyin_fini` on one context | **(b)** | [Register entry](upstream-divergences.md#a-second-pinyin_fini--zhuyin_fini-on-one-context-policy-row-105-class-b) |
| 106 | Candidate list over a system item a journal REMOVE took out | **(b)** for multiple rows; **pin behaviour reproduced** for a sole row with a positive facade total | [Register entry](upstream-divergences.md#candidate-and-prediction-suggestions-for-an-absent-phrase-item-policy-rows-106-and-106a) |
| 106a | Prediction list over a system item a journal REMOVE took out | **(b)** for two or more pre-dedup rows; **pin behaviour reproduced** for a sole row | [Register entry](upstream-divergences.md#candidate-and-prediction-suggestions-for-an-absent-phrase-item-policy-rows-106-and-106a) |
| 107 | System journal record names an absent token or an over-long item | **(b)** for NULL or allocation-end reads; **POLICY-ACCEPTED** for stale views | [Journal operations](upstream-divergences.md#journal-operations-use-their-own-item-policy-row-107); [record bounds](upstream-divergences.md#phrase-reads-and-writes-follow-the-header-inside-the-content-policy-rows-107-111-and-130). Maintainer ruling of 2026-11-24, revised: a payload is stored as it is, a MODIFY no larger than the item writes it in place, and a read takes the extent its header declares, as the pin does. |
| 108 | Short system journal ADD payload aborts at `memory_chunk.h:390` | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 109 | Sparse chunk's whole mapping retained after `fini` (`memory_chunk.h:72-78`) | **IMPLEMENTED**; wrapped-size residual **POLICY-ACCEPTED** | [Register entry](upstream-divergences.md#a-sparse-chunks-whole-mapping-is-retained-after-fini-policy-row-109). The wrapped-size residual is POLICY-ACCEPTED under the [mapping lifetime ruling](#external-api-misuse). |
| 110 | Kyoto Cabinet body read fails after `check`: `Bigram::load` and the pinyin table | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 111 | Phrase-content offset narrowing and item extent | **pin behaviour reproduced** inside the content; **(b)** for a read or write past the content end | [Register entry](upstream-divergences.md#phrase-reads-and-writes-follow-the-header-inside-the-content-policy-rows-107-111-and-130). Maintainer ruling of 2026-11-24, revised: inside the content, reads and writes follow the extent the item header declares, a write reaches every slot whose offset shares or overlaps its bytes, and content offsets wrap as the pin's `guint32` does. |
| 112 | Oversized user chunk or journal bulk save | **(b)** | [Register entry](upstream-divergences.md#an-oversized-user-chunk-or-journal-bulk-save-policy-row-112) |
| 113 | <a id="bdb-failed-handles"></a>Berkeley DB handles whose `DB->open` failed print `BDB1565` | **POLICY-ACCEPTED** (external API misuse) | [Register entry](upstream-divergences.md#berkeley-db-handles-whose-open-failed-policy-row-113). Basis: [external API misuse](#external-api-misuse). |
| 114 | Negative `MemoryChunk::load` payload read | **(b)** | [Register entry](upstream-divergences.md#a-negative-memorychunkload-payload-read-policy-row-114) |
| 115 | Consumed invalid UTF-8 in family E text rows or phrase-table queries | **(b)** | [Register entry](upstream-divergences.md#consumed-invalid-utf-8-in-utility-text-rows-or-phrase-table-queries-policy-row-115) |
| 116 | More than sixteen keys passed to the chewing-table test search | **(b)** | [Register entry](upstream-divergences.md#more-than-sixteen-keys-passed-to-the-chewing-table-test-search-policy-row-116). The expectation comes from the ruling and the pin's source. |
| 118 | Training a token whose library is unloaded writes a stale cached item | **(b)** for a write into the unloaded library's freed chunk; **POLICY-ACCEPTED** (approved divergence) for a write into a library still loaded | [Register entry](upstream-divergences.md#training-a-token-whose-library-is-unloaded-raises-a-stale-cached-items-reading-counts-policy-row-118). Basis: [the unloaded-token pronunciation rule](#unloaded-token-pronunciation-cache). |
| 119 | Token allocation past the last `USER_FILE` sub-index slot | **pin behaviour reproduced** | [Register entry](upstream-divergences.md#token-allocation-past-the-last-user_file-sub-index-slot-policy-row-119) |
| 120 | `ChewingKey` outside the table dimensions reaches the key string renderers | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 121 | Choosing an addon candidate when sub-index 5 is missing | **(b)** | [Register entry](upstream-divergences.md#choosing-an-addon-candidate-when-sub-index-5-is-missing-policy-row-121-class-b) |
| 123 | Oversized journal record payloads | **POLICY-ACCEPTED** (language artefact) | [Register entry](upstream-divergences.md#oversized-journal-record-payloads-policy-row-123). Basis: [internal language artefacts](#internal-language-artefacts). |
| 124 | Token getters on a phrase longer than sixteen characters | **(b)** | [Register entry](upstream-divergences.md#token-getters-on-a-phrase-longer-than-sixteen-characters-policy-row-124-class-b) |
| 125 | `gen_zhuyin_table` phrase ending in a truncated UTF-8 lead byte | **(b)** | [Register entry](upstream-divergences.md#gen_zhuyin_table-truncated-final-lead-byte-policy-row-125-class-b) |
| 126 | `gen_pinyin_table` first phrase ending in a truncated UTF-8 lead byte | **(b)** for the first-line indeterminate read; **POLICY-ACCEPTED** for stale later-line bytes | [Register entry](upstream-divergences.md#gen_pinyin_table-truncated-lead-byte-on-the-first-line-policy-row-126-class-b) |
| 127 | Generator phrase index of 256 or more, or negative | **(b)** | [Register entry](upstream-divergences.md#generator-phrase-index-of-256-or-more-or-negative-policy-row-127-class-b) |
| 128 | Pinyin-table row whose length is not a multiple of the record size | **pin behaviour reproduced** for a record size of 8, 16 or 32 bytes; **(b)** for any other size | [Register entry](upstream-divergences.md#pinyin-table-row-with-a-partial-record-policy-row-128-class-b) |
| 129 | User pinyin-index row whose length is not a multiple of the record size | **(b)** for a record of 12, 20, 24, 28 or 36 bytes; **pin behaviour reproduced** for 8, 16 or 32 bytes | [Register entry](upstream-divergences.md#user-pinyin-index-row-with-a-partial-record-policy-row-129-class-b) |
| 130 | Shipped system item whose readings pass the record end | **(b)** for a read past the content end | [Register entry](upstream-divergences.md#shipped-item-with-a-reading-past-the-content-end-policy-row-130-class-b); [record bounds](upstream-divergences.md#phrase-reads-and-writes-follow-the-header-inside-the-content-policy-rows-107-111-and-130). Maintainer ruling, 2026-11-24: a reading that crosses into a later record but stays inside the content matches the pin and is no divergence. |
| 131 | Aliased prediction prefix use-after-free | **(b)** | [Register entry](upstream-divergences.md#aliased-prediction-prefix-use-after-free) |
| 132 | NULL prediction prefix | **(b)** | [Register entry](upstream-divergences.md#null-prediction-prefix). By maintainer ruling a NULL prefix is a prefix that adds no token. |
| 133 | `gen_zhuyin_table` line with no frequency field | **(b)** | [Register entry](upstream-divergences.md#gen_zhuyin_table-missing-frequency-class-b) |
| 134 | `k_mixture_model_to_interpolation` lines that `taglib_read` cannot read | **(b)** | [undefined lines](upstream-divergences.md#k_mixture_model_to_interpolation-undefined-lines); [exhausted stream](upstream-divergences.md#an-exhausted-utility-stream-supplies-no-previous-line-policy-rows-134-and-162) |
| 135 | Malformed UTF-8 in tagged text | **POLICY-ACCEPTED** (no ported internals) | [Register entry](upstream-divergences.md#g_utf8_next_char-from-a-byte-that-leads-no-sequence). Basis: [no ported internals](#no-ported-external-library-internals). |
| 136 | Utility check macros write no message | **POLICY-ACCEPTED** (language artefact) | [Register entry](upstream-divergences.md#utility-check-macros-write-no-message). Basis: [external I/O](#external-io), [failure behaviour](#failure-behaviour). |
| 137 | KMM tool asserts write no macro text | **POLICY-ACCEPTED** (language artefact) | [Register entry](upstream-divergences.md#kmm-tool-asserts-write-no-macro-text) |
| 138 | `pinyin_choose_candidate` of an n-best row on an instance whose results lack it | **pin behaviour reproduced** | [Pin aborts reproduced](upstream-divergences.md#pin-aborts-reproduced) |
| 139 | A candidate pointer that is not a row of a live published list | **POLICY-ACCEPTED** (no ported internals) | [Register entry](upstream-divergences.md#a-candidate-pointer-that-is-not-a-row-of-a-live-published-list). Under the [no-ported-internals ruling](#no-ported-external-library-internals). |
| 140 | Chewing auxiliary substring over-read | **(b)** | [Register entry](upstream-divergences.md#chewing-auxiliary-substring-over-read) |
| 141 | Unterminated punctuation value over-read | **(b)** | [Register entry](upstream-divergences.md#unterminated-punctuation-value-over-read) |
| 142 | NULL string conversion after defined prior work | **(b)** | [Register entry](upstream-divergences.md#null-string-conversion-after-defined-prior-work). Under the no-input ruling of row 132. |
| 143 | Addon row chosen on a context whose addon dictionary has no item for its token | **(b)** | [Register entry](upstream-divergences.md#an-addon-row-chosen-on-a-context-whose-addon-dictionary-has-no-item-for-its-token-class-b) |
| 144 | `gen_pinyin_table` or `gen_zhuyin_table` phrase that is not valid UTF-8 | **(b)** | [Register entry](upstream-divergences.md#gen_pinyin_table-invalid-utf-8-phrase-class-b) |
| 145 | FlexibleBigram malformed record lengths | **(b)** | [Register entry](upstream-divergences.md#flexiblebigram-malformed-record-lengths) |
| 146 | Pinyin trellis adjusted cost: the S1 and S2 repair | **POLICY-ACCEPTED** (algorithm precondition) | [Register entry](upstream-divergences.md#pinyin-trellis-adjusted-cost--s1s2-repair). Under the [S1/S2 ruling](#s1-and-s2-one-ordered-adjusted-score). |
| 147 | Pinyin tail sort: the S3 repair | **POLICY-ACCEPTED** (algorithm precondition) | [Register entry](upstream-divergences.md#pinyin-tail-sort--s3-repair). Under the [S3 ruling](#s3-stable-descending-possibility). |
| 148 | Phrase segmentation writes no invalid-UTF-8 critical | **POLICY-ACCEPTED** (macro check, [no-critical exception](glib-libc-inventory.md#the-no-critical-exception)) | [Register entry](upstream-divergences.md#phrase-segmentation-writes-no-invalid-utf-8-critical); [macro checks](#external-io). |
| 149 | Phrase-library layout faults write no critical | **POLICY-ACCEPTED** (macro check, [no-critical exception](glib-libc-inventory.md#the-no-critical-exception)) | [Register entry](upstream-divergences.md#phrase-library-layout-faults-write-no-critical). As row 148. |
| 150 | Reproduced asserts write Rust's panic message, not the assertion line | **POLICY-ACCEPTED** (language artefact) | [Register entry](upstream-divergences.md#reproduced-asserts-write-rusts-panic-message-not-the-assertion-line). Basis: [failure behaviour](#failure-behaviour). |
| 151 | Candidate sorting guards the wrapping frequency order | **POLICY-ACCEPTED** (no ported internals) | [Register entry](upstream-divergences.md#candidate-sorting-guards-the-wrapping-frequency-order). Basis: [no ported internals](#no-ported-external-library-internals). |
| 152 | Zhuyin selection uses length, raw score and input order | **POLICY-ACCEPTED** (no ported internals) | [Register entry](upstream-divergences.md#zhuyin-selection-uses-length-raw-score-and-input-order). Basis: [no ported internals](#no-ported-external-library-internals). |
| 153 | Punctuation values contain whole words | **POLICY-ACCEPTED** (language artefact) | [Register entry](upstream-divergences.md#punctuation-values-contain-whole-words) |
| 154 | Stored gram partitions: phrase segmentation | **POLICY-ACCEPTED** (no ported internals) | [Register entry](upstream-divergences.md#stored-gram-partitions-phrase-segmentation) |
| 155 | Key positions past byte 65535 | **POLICY-ACCEPTED** (standing ruling) | [Register entry](upstream-divergences.md#key-positions-past-byte-65535). Under the [key-positions ruling](#key-positions-past-byte-65535). |
| 156 | FlexibleBigram unsorted-record search | **POLICY-ACCEPTED** (no ported internals) | [Register entry](upstream-divergences.md#flexiblebigram-unsorted-record-search) |
| 157 | Native objects whose database open failed | **POLICY-ACCEPTED** (language artefact) | [Register entry](upstream-divergences.md#native-database-objects-after-a-failed-open-policy-row-157) |
| 159 | Incomplete journal field | **POLICY-ACCEPTED** (language artefact) | [Register entry](upstream-divergences.md#incomplete-journal-records-stop-at-the-missing-field-policy-row-159) |
| 162 | Utility input after a failed final line read | **POLICY-ACCEPTED** (language artefact) | [Register entry](upstream-divergences.md#an-exhausted-utility-stream-supplies-no-previous-line-policy-rows-134-and-162) |
| 164 | Constraint spelling after an absent phrase lookup | **POLICY-ACCEPTED** (language artefact) | [Register entry](upstream-divergences.md#constraint-checks-use-the-current-tokens-item-policy-row-164) |
| 165 | Punctuation choice over an existing phrase span | **POLICY-ACCEPTED** (language artefact) | [Register entry](upstream-divergences.md#punctuation-constraint-abort-stays-at-the-clear-or-write-policy-row-165) |

Counted by each row's first disposition: **pin behaviour reproduced** 45 · **(b)** 42 · **POLICY-ACCEPTED** 23 · **no ABI divergence** 4 · **(a)** 1 · **HOST-DEPENDENT** 1 · **IMPLEMENTED** 1; **117 rows**.
