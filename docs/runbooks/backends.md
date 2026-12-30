# Backends — building under each store backend

This procedure builds and tests oxpinyin under each store backend.
See the [backend selection rule](../architecture.md#backend-selection).

## Selecting a backend

```sh
cargo nextest run --locked --workspace                                             # default
cargo nextest run --locked --workspace --no-default-features --features kyotocabinet
cargo nextest run --locked --workspace --no-default-features --features bdb
```

Disable default features when selecting a peer to avoid also enabling `tkrzw`.
The store build script finds tkrzw through `pkg-config tkrzw` and, on macOS,
the compression libraries through their pkg-config modules.
The platform's tkrzw installation is described in [setup](setup.md). On Linux, the
distribution's tkrzw is the default, and
[verification rule 9](verification.md#9-sound-tkrzw-library) decides whether it is sound; Linux CI selects Kyoto Cabinet
([Linux setup](setup.md#linux)).

## System libraries

| backend | Debian/Ubuntu packages | macOS (Homebrew) |
| --- | --- | --- |
| tkrzw | `libtkrzw-dev pkg-config g++` on Debian and Kali; Fedora: `tkrzw-devel`. Ubuntu's `libtkrzw` is defective ([finding](../findings/tkrzw-distro-compat.md)); [verification rule 9](verification.md#9-sound-tkrzw-library) decides whether a library is sound | `tkrzw` (see [macOS setup](setup.md#macos); `cargo check`/`clippy` never link and are not evidence) |
| kyotocabinet | `libkyotocabinet-dev pkg-config g++` (the cxx bridge is C++) | `kyoto-cabinet`; the keg ships `kyotocabinet.pc` and pkg-config resolves it. The backend links at link time, so bare-name dylib lookup does not apply |
| bdb | `libdb-dev` (resolves to `libdb5.3-dev`) `libclang-dev pkg-config`; Fedora: `libdb-devel` | `berkeley-db@5`: 5.3.28 under the Sleepycat license, the surveyed version. The default `berkeley-db` formula is 18.1 AGPL-3.0-only and stays unusable. The keg is keg-only and ships no `.pc`, so the [overrides](#discovery-and-overrides) point at it |

Berkeley DB and Kyoto Cabinet use system libraries. The tkrzw source for each
use is in [Linux setup](setup.md#linux) and [verification rule 9](verification.md#9-sound-tkrzw-library).

- Berkeley DB is bound through its C header. No copy of it is compiled into any oxpinyin
  artifact.
- tkrzw is bound through a cxx bridge over its C++ classes
  (`src/dictionary/store/tkrzw/bridge.rs`, with the adapter
  `adapter.cc`). The bridge is compiled against the installed tkrzw headers and linked
  to the system libtkrzw.
- Kyoto Cabinet is bound through a cxx bridge
  (`src/dictionary/store/kyotocabinet/bridge.rs`, with the adapter
  `adapter.cc`) that compiles its header code into the facade, as the libpinyin
  build does ([packaging](../packaging.md#kyoto-cabinet-build-headers-must-match-the-installed-library)).
  The system libkyotocabinet supplies the rest.

If the development package is missing, the build fails at `build.rs` with a message
that names the package. It never falls back to downloading or compiling its
own copy.

A downstream package's build-time and runtime dependencies are in
[packaging](../packaging.md#build-and-runtime-dependencies).

## Discovery and overrides

The `glib-sys` build script asks `system-deps` for `glib-2.0` and
`gobject-2.0`. If pkg-config is unavailable or cannot find them, set
`SYSTEM_DEPS_GLIB_2_0_NO_PKG_CONFIG=1` and
`SYSTEM_DEPS_GOBJECT_2_0_NO_PKG_CONFIG=1`. Set
`SYSTEM_DEPS_GLIB_2_0_SEARCH_NATIVE` and
`SYSTEM_DEPS_GOBJECT_2_0_SEARCH_NATIVE` to their library directories, and
`SYSTEM_DEPS_GLIB_2_0_LIB` and `SYSTEM_DEPS_GOBJECT_2_0_LIB` to their
library names.

`system-deps` finds every backend from `[package.metadata.system-deps]` in
`Cargo.toml`, as the `configure.ac` of libpinyin does.

- tkrzw and Kyoto Cabinet are found through `tkrzw.pc` and `kyotocabinet.pc`.
  A missing `.pc` file is a hard error.
- Berkeley DB is never looked up
  through pkg-config. With no override, the build reads `db.h` from the default include path of the compiler
  and links `-ldb`.
- A self-built tkrzw is
  selected with `PKG_CONFIG_PATH` and the runtime library path.

These `system-deps` variables reach an installation outside the
defaults. `<NAME>` is `KYOTOCABINET` or `BDB`. The first
three replace what the `.pc` file reports, and `build.rs` tracks each of them:

| variable | effect |
| --- | --- |
| `SYSTEM_DEPS_<NAME>_INCLUDE` | the header directory (bindgen and the tkrzw and Kyoto Cabinet bridges read it) |
| `SYSTEM_DEPS_<NAME>_SEARCH_NATIVE` | the build-time link-search path |
| `SYSTEM_DEPS_<NAME>_LIB` | the library name, for a name other than `db` or `kyotocabinet` (vcpkg installs `libdb48.lib`: `SYSTEM_DEPS_BDB_LIB=libdb48`) |
| `SYSTEM_DEPS_KYOTOCABINET_NO_PKG_CONFIG` | `1` skips the `.pc` lookup; `SYSTEM_DEPS_KYOTOCABINET_LIB` must then name the library |
| `SYSTEM_DEPS_BDB_NO_PKG_CONFIG` | `build.rs` defaults it to `1` and `SYSTEM_DEPS_BDB_LIB` to `db`; an explicitly set value wins |
| `SYSTEM_DEPS_LINK`, `SYSTEM_DEPS_<NAME>_LINK` | `static` links statically |

`_INCLUDE` and `_SEARCH_NATIVE` take path lists (split on `:`, or `;` on Windows), and `_LIB` takes space-separated names.

A shared library outside the loader's default paths is made visible before
tests or utilities run: through the system loader configuration, or with its
directory added to `LD_LIBRARY_PATH` on Linux, `DYLD_LIBRARY_PATH` on macOS,
or `PATH` on Windows.

Homebrew's `berkeley-db@5` is keg-only and ships no `.pc`. The macOS
`sanitize` recipe sets these four variables from `brew --prefix berkeley-db@5`:
`SYSTEM_DEPS_BDB_NO_PKG_CONFIG=1`, `SYSTEM_DEPS_BDB_LIB=db`,
`SYSTEM_DEPS_BDB_SEARCH_NATIVE=<prefix>/lib` and
`SYSTEM_DEPS_BDB_INCLUDE=<prefix>/include`. A hand-run
`cargo` needs the same four exported. The build script never calls `brew`.

`BINDGEN_EXTRA_CLANG_ARGS` reaches bindgen as usual. A change to any of these variables
regenerates the declarations, so no stale set stays behind.
The generated bindings are deliberately not committed. They cross the
ABI by layout, not as opaque handles. Generating them from
the installed header keeps the declarations and the linked `.so` in
step by construction. `codegen/store.rs` gives the
full reasons.

The Berkeley DB backend refuses at open any linked libdb other than 5.3
(`check_runtime_version` in `src/dictionary/store/bdb/ffi.rs`).
The refusal precedes the profile check and writes nothing in the user directory.
The build defaults to `-ldb`, not a version-specific library name, and
accepts the library overrides above. It does not enforce 5.3 at link time.
Linux `libdb-dev` and Homebrew `berkeley-db@5` are the surveyed 5.3.

## Fixtures per backend

`fixtures/w3/<db|kct|tkt>/` is the committed mini data set, one directory per
backend with the native file names of each backend. `fixtures/w3/README.md`
records how it was written.

## Switching is a format transition

A backend does not open a user directory that another backend wrote:

- The `database format` line of `user.conf` names the backend family.
- A profile that does not conform is wiped on open, exactly as the `check_format` of libpinyin does.
- The DBM files carry the libpinyin names on Kyoto Cabinet, tkrzw and
  Berkeley DB.

The same thing happens when a distribution switches the
backend of its libpinyin. A change of the default backend is the same
transition for from-source builds: a user store that a build on
the earlier default wrote is wiped on open under the same rule (see the
[compatibility policy](../findings/compatibility-policy.md)).
