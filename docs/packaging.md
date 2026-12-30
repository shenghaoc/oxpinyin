# Packaging oxpinyin as a C library (cargo-c)

This page is for integrators and packagers.

This document records how `oxpinyin-capi` is packaged and installed as a shared and static C library, and the decisions behind it.
On Linux, the installed tree is a drop-in for a same-backend libpinyin build.
Consumers such as `ibus-libpinyin` link the 79-symbol `pinyin.h` surface exactly as they link upstream (`libpinyin.pc`, `-lpinyin`, `libpinyin.so.15`) and need no source changes.
The same applies to `oxzhuyin-capi` and `libzhuyin`.

oxpinyin maps system and addon data files with memmap2 `MmapOptions::map_copy`.
System and addon data files must not be truncated or rewritten in place while a process has them mapped.
Truncation can raise SIGBUS on Unix; an in-place write can silently change the bytes the library reads because a private, copy-on-write mapping is not a snapshot.
On Unix, replacing a file by rename, as package managers do, is safe because the mapping keeps the old inode.

## Trainer utility layout

Peng Wu's [libpinyin/trainer](https://github.com/libpinyin/trainer/tree/b1927376735c0c1042d72af2eca0e25c53595724)
at `b1927376735c0c1042d72af2eca0e25c53595724` (the repository has no tags) changes into the `data/` directory of a libpinyin tree before it calls the utilities.
The tools build with the [native setup](runbooks/setup.md), and two new trees are staged:

```sh
just build --locked -p oxpinyin-utils --bins
just trainer-layout /absolute/path/trainer-tools --bin-dir target/debug
just trainer-layout /absolute/path/trainer-evals --bin-dir target/debug
```

The recipe delegates to `tools.dev.packaging`.
It copies all 21 pin-named utilities into `utils/storage/`, `utils/segment/` and `utils/training/`.
It writes `data/Makefile` and copies the [configuration template](../data/table.conf.in) to `data/table.conf.in`.
The copies keep executable permissions and survive a Cargo clean; native shared-library dependencies must still be available.
The destination must not exist.
The recipe resolves symlinks in the destination path and refuses a destination under a directory that has a `.git` entry (a directory, a gitfile or a symlink).
It also refuses, before it writes anything, when it cannot inspect the destination or one of those entries.
It does not detect a work tree that has no `.git` entry, such as a `core.worktree` setup.
`--bin-dir` selects another build or profile directory; its default is `$CARGO_TARGET_DIR/debug` or `target/debug`.
The recipe installs nothing system-wide and copies no trainer code or model data.

In the trainer's `lib/myconfig.py`, set `m_tools_dir` (returned by `getToolsDir()`) to `/absolute/path/trainer-tools` and `m_evals_dir` (returned by `getEvalsDir()`) to `/absolute/path/trainer-evals`.
Both name the tree roots, not their `data/` subdirectories.
The two trees stay separate: evaluation replaces `interpolation2.text` and regenerates its binary data.

Copy the model's textual tables and `interpolation2.text` into each `data/`.
From each `data/`, render `table.conf` for the tools' DBM backend and run `make`.
The default tkrzw build uses these commands:

```sh
sed 's/@DATABASE_FORMAT@/Tkrzw/' table.conf.in > table.conf
make
```

The peer backends use `BerkeleyDB` or `KyotoCabinet` in place of `Tkrzw`.
Supply the trainer’s held-out inputs as well: `data/estimates.db` for the tools tree, and `data/deleted_bigram.db` and `data/evals2.text` for the eval tree.
This recipe stages a layout; it does not prepare a corpus, download model20 or run the trainer.

The generated Makefile provides the trainer's default build, `clean` and `modify LAMBDA_PARAMETER=...` targets.
Build and clean use the pin's file lists and the exact relative utility calls from
[`data/Makefile.am:18–69` at `074a2219c90feaf962d0d24f034514033ece5f99`](https://github.com/libpinyin/libpinyin/blob/074a2219c90feaf962d0d24f034514033ece5f99/data/Makefile.am#L18-L69).
`modify` keeps the first `table.conf` as `data/.trainer-table.conf` and applies the pin's lambda substitution again to that baseline on every call. When you replace `table.conf`, remove `data/.trainer-table.conf` so the next `make modify` uses the replacement.
The generated Makefile runs no `git` command; it does not run the pin's checkout-wide `git reset --hard`.

The trainer requires `/usr/bin/make`; the staged Makefile uses `rm`, `cp` and `sed`.
The pin's optional model-download rule (`wget`, `tar`) is not staged, so supply the data first.

The table lists every utility that the trainer reaches.
Paths are relative to `data/`, and each path maps to the **same basename** in `oxpinyin-utils`.
All 15 are ported.

| Trainer source at `b1927376` / pin make rule | Relative utility path |
|---|---|
| `segment.py:32,35` | `../utils/segment/spseg`, `../utils/segment/ngseg` |
| `mergeseq.py:35` | `../utils/segment/mergeseq` |
| `generate.py:32` | `../utils/training/gen_k_mixture_model` |
| `estimate.py:39` | `../utils/training/estimate_k_mixture_model` |
| `tryprune.py:22` | `../utils/training/validate_k_mixture_model` |
| `tryprune.py:35` | `../utils/training/export_k_mixture_model` |
| `tryprune.py:53` | `../utils/training/k_mixture_model_to_interpolation` |
| `tryprune.py:78` | `../utils/training/merge_k_mixture_model` |
| `tryprune.py:119` | `../utils/training/prune_k_mixture_model` |
| `evaluate.py:59,101` | `../utils/training/estimate_interpolation`, `../utils/training/eval_correction_rate` |
| `evaluate.py:45` → pin `data/Makefile.am:60–62` | `../utils/storage/gen_binary_files`, `../utils/storage/import_interpolation`, `../utils/training/gen_unigram` |

`gen_pinyin_table` appears only in trainer helper comments, not as a call.
The six additional staged pin utilities are storage `gen_pinyin_table`, `gen_zhuyin_table` and `export_interpolation`, and training `gen_ngram`, `gen_deleted_ngram` and `import_k_mixture_model`.
No utility port in this inventory is missing; the trainer's own Python scripts stay external.

## Why cargo-c

`oxpinyin-capi` is a `cdylib` that must be installed like any other C library: a versioned `.so`, an unversioned linker symlink, `pinyin.h` and a `pkg-config` file.
`cargo cbuild` and `cargo cinstall` derive the install layout and SONAME from Cargo metadata.
cargo-c cannot produce a complete libpinyin `.pc` ([Locating the model data](#locating-the-model-data-pkgdatadir)) or a versioned shared library ([Export gate](#export-gate)).
On Linux, `tools/dev/packaging.mk` therefore wraps `cargo cinstall`, as an upstream build system does: its build step builds and links the libraries and writes the `.pc`, and its install step only copies them.
The [release recipes](#release-artifacts-release-packagesyml) run it from each distribution's build driver.
`just packaging install` runs its build goal and then its install goal on Linux, and wraps `cargo cinstall` itself on macOS.
It runs from the checkout with the [ordinary native setup](runbooks/setup.md); its first `uv run` provisions its managed interpreter.
The packaging commands supervise builds and links, with cancellation handling.

## Metadata on `oxpinyin-capi`

`capi/Cargo.toml` carries the full contract.
The installed tree takes libpinyin's own binary identity: SONAME `libpinyin.so.15`, `libpinyin.pc` and headers under `libpinyin-2.11.92/`.
The source tree keeps the oxpinyin names.
`docs/findings/installed-naming.md` holds the full rationale and the measured gates.
In short:

- `[lib] crate-type = ["cdylib", "rlib"]`.
  Plain Cargo builds produce the C ABI cdylib and an rlib that fuzz targets and Rust tests can use in-process.
  cargo-c chooses its own crate types.
- `[features] capi = []`.
  cargo-c identifies the crate to package by the presence of a `capi` feature; without it, cargo-c skips the crate.
- `[package.metadata.capi.header] generation = false`, `subdirectory = "libpinyin-2.11.92"`.
  `pinyin.h` and its two companion headers ship **verbatim** under libpinyin's version-stamped include subdirectory and are never regenerated.
- `[package.metadata.capi.pkg_config] name = "libpinyin"`, `version = "2.11.92"`.
  The `.pc` answers to libpinyin's own name and a libpinyin version, so the `>=` constraints of consumers resolve.
  cargo-c's own `.pc` is incomplete (a closed seven-key field set); `just packaging install` overwrites it with the file that it computes from the crate's `.pc.in` template.
- `[package.metadata.capi.library] name = "pinyin"`, `version = "15.0.0"`, `versioning = true`.
  The INSTALLED artifact is the drop-in `libpinyin.so.15`.
  The library target has Cargo's default name, `oxpinyin_capi`, so the in-tree gates find `target/debug/liboxpinyin_capi.so`.

No `"."` first-member entry is necessary: that cargo-c requirement applies only when the exported crate is the workspace **root**.
Here the crate is a normal member (`capi`), selected by the `capi` feature and `-p oxpinyin-capi`.

## Consumer detection

ibus-libpinyin, like any other C consumer, detects the library exactly as it detects upstream.
The `.pc` name is `libpinyin`, not `oxpinyin`, and the version it reports is libpinyin's, so existing `>=` constraints resolve:

```autoconf
PKG_CHECK_MODULES(LIBPINYIN, [libpinyin >= 2.11.92])
```

Nothing in the installed tree carries the `oxpinyin` or `oxpinyin_capi` name.
Those names exist only in the source tree and in the Rust artifact names under `target/`.

## User data across the takeover

Each oxpinyin release lane is built on the same backend as the distribution's libpinyin ([lane table](#release-artifacts-release-packagesyml)).
It keeps the user directory as that backend's native user files, exactly as the libpinyin build it replaces does.
The profile is the one that ibus-libpinyin keeps under `~/.cache/ibus/libpinyin/`.
The [libpinyin FAQ](https://github.com/libpinyin/libpinyin/wiki/libpinyin-FAQ) tells users to reset that directory by deleting its `user.conf`:

- **Same backend: nothing changes.** `user.conf`, `user_bigram.db`, `user_pinyin_index.bin`, `user_phrase_index.bin`, `user.bin` and the `*.dbin` logs are the backend's native files.
  The Kyoto Cabinet lanes (Fedora, Arch) keep the same files that a KC-built libpinyin keeps.
  The tkrzw lane (Debian) keeps the same files that a tkrzw-built libpinyin keeps.
  The round trip against pin-built oracles is in [user-store](design/dictionary.md#the-user-store).
- **Different backend: fresh start, as with libpinyin.** A build on another backend cannot read the user directory and starts fresh.
  libpinyin's tkrzw build cannot read its Berkeley DB user files either (`check_format`; Debian's BerkeleyDB→Tkrzw switch carried a `debian/NEWS` warning).
  A distribution whose users cross a backend boundary when they install a takeover package is expected to carry the same `debian/NEWS`-style notice.
  Users who want to keep their phrases can use the dictionary export and import of their frontend (ibus-libpinyin's Import/Export).
  These use libpinyin's ordinary ABI, which carries the user phrase dictionary but not the trained bigram.

## Static libraries

cargo-c always builds a `.a` for a `staticlib` crate and has **no** metadata setting to suppress it.
The install step of `tools/dev/packaging.mk` therefore installs `libpinyin.a` and `libzhuyin.a` beside the `.so`.
Each release package then follows the distribution package that it replaces:

- **Debian:** the `-dev` package ships both archives (its `.install` file lists them).
  Debian's `libpinyin15-dev` and `libzhuyin-dev` 2.11.92-1 do the same: their `.install` files list `usr/lib/*/libpinyin.a` and `usr/lib/*/libzhuyin.a`.
- **Fedora:** the RPM's `%install` removes both archives by name, so `-devel` ships none.
  Fedora's `libpinyin-devel` 2.11.92-1 ships none either: its spec configures with `--disable-static`, and it has no `-static` subpackage.
- **Arch:** makepkg's default `!staticlibs` option removes both archives when it builds the package, so the package ships none.
  Arch's libpinyin 2.10.3-2 is built with the same option: its `.BUILDINFO` lists `!staticlibs`.

The `.pc` files mirror the pin's and have no `Libs.private`.
A static link against `libpinyin.a` must pass the platform libraries itself (`-lgcc_s -lutil -lrt -lpthread -lm -ldl -lc`), plus the selected backend library.

## The four version streams

The four streams are independent and change for different reasons:

1. **Crate version.** The crates inherit `[workspace.package].version` from [Cargo.toml](../Cargo.toml).
   It versions the Rust API: before 1.0, a 0.x minor release can break it ([interface ruling](constitution.md#external-interfaces)).
   The C API and ABI follow the pin instead: libpinyin and libzhuyin `2.11.92`, SONAME major `15`.
   A change of the crate version does not change the C ABI.
2. **`.so` SONAME:** `libpinyin.so.15` (`libzhuyin.so.15`), from `[package.metadata.capi.library] version = "15.0.0"`.
   This is upstream's own ABI number (`libpinyin_abi_current=15` in its configure.ac).
   It makes the drop-in a drop-in, because every consumer already records `libpinyin.so.15` in `DT_NEEDED`.
   It changes only when upstream increases its ABI current, never with the crate version.
3. **Pinned oracle:** libpinyin `2.11.92`.
   A re-pin of the oracle is a deliberate event with its own re-freeze ([goldens and pins](runbooks/goldens-and-pins.md#3-the-oracle-pin)), independent of the crate version and SONAME.
   The installed identity of the drop-in (the `.pc` `Version:`, the `libpinyin-<version>/` header subdirectory and the versioned Provides of the packages) is the pin's own `configure.ac` version and changes with it.
   Its one source is `libpinyin_tag` in `tools/oracle/oracle-pin.txt`.
   `just packaging install` reads it and checks both crates’ `[package.metadata.capi]` tables against it, and `just packaging pc-version` prints it for package assembly.
4. **Parity pins:** the [frozen parity numbers](runbooks/goldens-and-pins.md#2-the-frozen-parity-numbers).
   These freeze the output that the oracle is held to; packaging must not move them.

Streams 1 and 2 are decoupled by construction.
Without an explicit setting, cargo-c derives the SONAME from the crate version (`0.x` gives SONAME `libpinyin.so.0.x`, which changes on every minor bump).
So `library.version` is set explicitly and must stay at upstream's ABI number, whatever the crate version does.
A package version (stream 1, the release tag) therefore never appears in a filename that the dynamic linker reads.

## Fedora recipe

The release lane's spec builds with `rpmbuild -bb`. `just packaging release-recipe fedora kyotocabinet <version> <outdir>` writes it (`RPM_SPEC` in `tools/dev/packaging_templates.py`).
Fedora's cargo-rpm-macros have no cargo-c macros: `%cargo_cbuild` and `%cargo_cinstall` do not expand in Rawhide.
The spec therefore runs the Makefile with Fedora's own make macros:

```specfile
BuildRequires:  cargo-rpm-macros
BuildRequires:  cargo-c
BuildRequires:  kyotocabinet-devel
Source1:        LICENSE.dependencies
Provides:       bundled(crate(bitflags)) = 2.13.2
# ... one bundled(crate(...)) Provides for each linked crate
%prep
%autosetup -n oxpinyin-%{version}
%cargo_prep -v vendor
cp -p %{SOURCE1} .

%build
%{make_build} -f tools/dev/packaging.mk BACKEND=kyotocabinet PROFILE=rpm CARGO_FLAGS='--profile rpm --frozen' prefix=%{_prefix} libdir=%{_libdir} includedir=%{_includedir} pc_exec_prefix=%{_exec_prefix}

%install
%{make_install} -f tools/dev/packaging.mk BACKEND=kyotocabinet PROFILE=rpm CARGO_FLAGS='--profile rpm --frozen' prefix=%{_prefix} libdir=%{_libdir} includedir=%{_includedir} pc_exec_prefix=%{_exec_prefix}
rm -- %{buildroot}%{_libdir}/libpinyin.a %{buildroot}%{_libdir}/libzhuyin.a
install -Dm644 -t "crate-licenses/bitflags-2.13.2" 'vendor/bitflags-2.13.2/LICENSE-APACHE' 'vendor/bitflags-2.13.2/LICENSE-MIT'
# ... one install line for each linked crate

%files
%license LICENSE LICENSE.dependencies crate-licenses/*
```

`%cargo_prep -v vendor` points cargo at the vendored crates, offline. It adds the `rpm` profile, which inherits `release` with `debug = 2`.
Fedora's `%build` and `%install` export the distribution's flags themselves, including `CFLAGS`, `CXXFLAGS`, `LDFLAGS`, `RUSTFLAGS` and `CC=gcc`.
The link therefore takes Fedora's `LDFLAGS` ([export gate](#export-gate)).
The spec sets no flag itself.
It passes the directories of Fedora's `%configure`, so the `.pc` files record `exec_prefix`, `libdir` and `includedir` as literal paths, as Fedora's own do.
The `License` tag, the `bundled(crate(...))` Provides and `LICENSE.dependencies` name the crates that the libraries link: their normal dependency tree, the same set as the Debian copyright stanzas.
The `License` tag and `LICENSE.dependencies` also name the Rust standard library (`rust-std <rustc version>`), which the libraries link statically; `cargo tree` does not list it.
The toolchain's licence is `MIT OR Apache-2.0`, and the Fedora and Arch packages distribute the standard library under Apache-2.0. They install the Apache-2.0 text as `rust-std-<version>/LICENSE-Apache-2.0`, beside the per-crate licence directories, from a linked crate under that licence.
A crate in `LICENSE_ELECTIONS` (`tools/dev/packaging.py`) is distributed under one licence of its disjunction: siphasher, under Apache-2.0.
Each lane's metadata names the election: the crate's `debian/copyright` stanza, its `LICENSE.dependencies` line and a comment above the PKGBUILD's `license` array.
The crate ships only a notice, so the Fedora and Arch packages install the Apache-2.0 text beside it, from another linked crate under that licence; Debian refers to `/usr/share/common-licenses/Apache-2.0`.
The recipe generation writes them.
`%install` copies each of those crates' licence files into `crate-licenses/<crate>-<version>/`, and `%license` ships the directories under `/usr/share/licenses/<name>/`, with the files and layout of the Arch package.
The spec does not use `%cargo_vendor_manifest`: it names every vendored crate, dev and build dependencies included, and takes no filter.
`%cargo_license_summary` does not take the same set either, so the spec does not use it.
rpmbuild builds the debug packages as it does by default.

## Debian recipe

The release lane's `debian/` directory builds with `dpkg-buildpackage -b`. `just packaging release-recipe debian tkrzw <version> <outdir>` writes it (`DEB_*` in `tools/dev/packaging_templates.py`):

```makefile
# debian/control
Build-Depends: debhelper-compat (= 13), cargo, rustc, cargo-c, make, pkgconf, g++, libglib2.0-dev, libtkrzw-dev, liblzma-dev, liblz4-dev, libzstd-dev, zlib1g-dev
```

```makefile
# debian/rules
export DEB_BUILD_MAINT_OPTIONS = hardening=+all
DPKG_EXPORT_BUILDFLAGS = 1
include /usr/share/dpkg/buildflags.mk
include /usr/share/dpkg/architecture.mk

PACKAGING = $(MAKE) -f tools/dev/packaging.mk BACKEND=tkrzw CARGO_FLAGS='--release --frozen' \
	prefix=/usr libdir=/usr/lib/$(DEB_HOST_MULTIARCH) pc_libdir='$$$${prefix}/lib/$(DEB_HOST_MULTIARCH)'

%:
	dh $@

override_dh_clean:
	dh_clean -XCargo.toml.orig

override_dh_auto_build:
	$(PACKAGING)

override_dh_auto_install:
	$(PACKAGING) install DESTDIR=$(CURDIR)/debian/tmp

override_dh_gencontrol:
	dh_gencontrol -- -Vrustc:Version='$(shell dpkg-query -W -f='$${source:Version}' rustc)'
```

The build step builds the cargo-c staticlibs. It links `libpinyin.so.15` and `libzhuyin.so.15` from them with their `.ver` scripts ([export gate](#export-gate)).
`libpinyin.so.15` then exports the 79 `pinyin_*` symbols under the `LIBPINYIN` version node, and no `cxxbridge1$*` symbol.
The build step also writes the complete `.pc` files, and the install step only copies what the build step left.
`pc_libdir` gives them the prefix-relative `libdir` and `pkgdatadir` of Debian's own `.pc` files (`${prefix}/lib/<multiarch>`).
The Arch PKGBUILD passes no `libdir`, so its `.pc` files keep autoconf's `${exec_prefix}/lib`, as Arch's own do.
A plain `cargo cinstall` shared library has no symbol versions and exports the cxx runtime, so the recipe does not install it.
dh_shlibdeps computes the runtime package's dependencies. dh_strip moves its debug symbols into the `-dbgsym` package.
`dh_clean -X` keeps the vendored `Cargo.toml.orig` files, because cargo verifies their checksums.

The link passes the environment's `LDFLAGS` ([export gate](#export-gate)), and cc-rs reads `CFLAGS` and `CXXFLAGS` when it compiles the C++ bridges.
dpkg-buildpackage has not exported these flags since dpkg 1.16.1, so the recipe exports them itself: `buildflags.mk` with `DPKG_EXPORT_BUILDFLAGS` exports the values that dpkg-buildflags gives.
`hardening=+all` is the option that Debian's libpinyin package sets.
dpkg-buildflags omits `-Wl,-z,now` by default, so without that option the library has no `BIND_NOW`.
The recipe names no flag itself.

`debian/copyright` names the project and the upstream notices of the verbatim pin headers.
A `Files: vendor/*` stanza states that each vendored crate keeps its own copyright and licence files, and that only the crates with their own stanza are linked; the others are build-time only and in no binary package.
It also names the copyright and the licence of each crate that the libraries link, read from the vendored crates.
Its header names the Rust standard library, which the libraries and the archives link statically.
Both packages therefore carry `Static-Built-Using: rustc (= <version>)`, the installed rustc source version, as Debian's own Rust packages do.

## Build and runtime dependencies

A downstream Linux package built with a native-library backend
(tkrzw, Kyoto Cabinet, Berkeley DB) needs these tools at build time only:

- `pkg-config`: `system-deps` uses it to locate the library;
- `libclang` (Berkeley DB): `bindgen` uses it to read the C headers of Berkeley DB;
- a C++ compiler (tkrzw, Kyoto Cabinet): `cxx-build` uses it to compile the tkrzw and Kyoto
  Cabinet bridges against their C++ headers.

None of them is linked, and none of them appears in the runtime dependency set.
Each backend splits into its own `lib*-dev` / `lib*` pair (`libdb5.3` / `libdb5.3-dev` on Debian,
`libdb` / `libdb-devel` on Fedora). The Kyoto Cabinet facades list `libstdc++.so.6` and
`libm.so.6` in `DT_NEEDED`, as the Kyoto Cabinet build of libpinyin does. Both
are already dependencies of libkyotocabinet.

On Linux GNU targets, the cargo cdylib links and the [versioned link](#export-gate) pass
`-Wl,-z,pack-relative-relocs`, which packs the relative relocations into `DT_RELR`.
The versioned link decides by the C compiler, not by its target triple: it passes the option when the compiler's `<features.h>` defines `__GLIBC__`.
Fedora's gcc, for example, reports `x86_64-redhat-linux`, a triple without `-gnu`.
The packed library needs glibc 2.36 or later at run time: it requires the `GLIBC_ABI_DT_RELR` version of `libc.so.6`.
GNU ld packs them from binutils 2.38 on x86_64.
An older GNU ld, and GNU ld 2.42 for arm64, ignore the option with a warning and link without `DT_RELR`.
macOS and Windows links do not change.

## Kyoto Cabinet: build headers must match the installed library

The Kyoto Cabinet backend compiles Kyoto Cabinet's header code into the facade, as libpinyin's Kyoto Cabinet build does.
The adapter of the cxx bridge (`src/dictionary/store/kyotocabinet/adapter.cc`) constructs `TreeDB`, `HashDB`, `ProtoTreeDB` and `StashDB` from the installed headers.
That compiled code calls the out-of-line functions of the system libkyotocabinet and shares its object layouts.
So the headers that a package builds against must be the same Kyoto Cabinet version as the libkyotocabinet it runs with.

A package builds against the distribution's `libkyotocabinet-dev` or `kyotocabinet-devel` for the `libkyotocabinet` it ships.
The facade must be rebuilt whenever the version of that library changes, as libpinyin's package must be.
The backend checks only that the running library is 1.2.x (`check_runtime_version` in `src/dictionary/store/kyotocabinet/ffi.rs`); it does not detect a header/library mismatch.
A context open with another version fails before the profile check and writes nothing in the user directory.

## Locating the model data (`pkgdatadir`)

libpinyin's own `.pc` exports `pkgdatadir`, `database_format`, `libpinyinincludedir` and `libpinyin_binary_version`, and consumers read them.
ibus-libpinyin's build resolves its system data directory from `pkgdatadir` and refuses to configure without it.
cargo-c cannot emit custom pkg-config variables: its `[package.metadata.capi.pkg_config]` is a closed seven-key set.
It also cannot skip writing its own incomplete `libpinyin.pc`.

The contract is therefore carried outside cargo-c.
`just packaging install` computes the complete `.pc` file from each crate's `.pc.in` template: no build script writes it, and it reads nothing from Cargo's build directory.
On Linux the build step of `tools/dev/packaging.mk` does this with sed, as the pin's `config.status` does, and the install step copies the result; on macOS `tools/dev/packaging.py` does it.
The `.pc` therefore states the backend and the directories of the build that linked the library.
It fills the version, binary version, database format and install-time placeholders and **overwrites** the file that cargo-c installed.
Both templates are the pin's own `.pc.in`, and the wrapper substitutes what the pin's configure substitutes:

- `exec_prefix=${prefix}`;
- `libdir` and `includedir` as the given `--libdir` and `--includedir`, verbatim;
- without those options, autoconf's prefix-relative `${exec_prefix}/lib` and `${prefix}/include`.

The installed file is therefore byte-identical to the pin's for the same layout and backend; `just packaging check-pc-metadata` diffs the two trees.
A bare `cargo cinstall` without the wrapper leaves the incomplete file.
`docs/findings/installed-naming.md` records that silent window and its gates.

`pkgdatadir` follows upstream's convention exactly: it points one level *above* the data, at `${libdir}/libpinyin`.
The model is in `${pkgdatadir}/data`: `table.conf`, the phrase and pinyin indexes, `bigram.db` and the chunk file of each library.
`pinyin_init` and `zhuyin_init` take that `data` directory as their `systemdir`.
They return NULL when the open fails, as for a missing or refused `table.conf`.
A database in another store format does not fail the init, as it does not fail the pin's: the context opens and its lookups find nothing.
For that reason, each release lane is built under the one backend that matches the distribution's data, and its smoke programs fail when a guess has no candidate ([Release artifacts](#release-artifacts-release-packagesyml)).

**The library install ships no data of its own**, except the Arch release package.
The distributions' `libpinyin-data` (Debian, Fedora) stays in place and is read as it is.
Data generation with the pin's program sequence from `oxpinyin-utils` is a separate deliverable, not part of `cargo cinstall`.

## Relocation

The generated `.pc` derives every path from `${prefix}` and contains no baked absolute paths, so a `DESTDIR` install relocates cleanly.
When the prefix is a system path (`/usr`), `pkg-config --cflags --libs libpinyin` returns only `-lpinyin`, plus glib from `Requires`.
The reason is that pkg-config omits `-I/usr/include -L/usr/lib64`.
`pkg-config --define-prefix`, or `PKG_CONFIG_SYSROOT_DIR` as distribution build roots use it, resolves the staged paths.
This is the standard DESTDIR relocation mechanism, not a defect.

## Drop-in identity

A consumer loads the replacement with `dlopen("libpinyin.so.15")`, or through `DT_NEEDED`, with no source change.
Three properties decide whether that works.

**SONAME.** The pin's `configure.ac` sets `libpinyin_abi_current = 15` and `libpinyin_abi_revision = 0`.
libtool's `-version-info 15:0` gives the SONAME `libpinyin.so.15`, and a consumer records that string in `DT_NEEDED`.
`capi/build.rs` passes it as a `cdylib` link argument.
`[package.metadata.capi.library]` `name = "pinyin"` / `version = "15.0.0"` names the installed file.
`libzhuyin.so.15` follows the same rule.

**Symbol versioning.** The pin defines its symbols under the `LIBPINYIN` version node (`pinyin_init@@LIBPINYIN`).
A linked consumer therefore records `File: libpinyin.so.15 → Name: LIBPINYIN` in `.gnu.version_r`.
Three library shapes behave differently against that reference:

| Library shape | Outcome |
| --- | --- |
| No version definitions | loads and runs; glibc warns `no version information available` once per start |
| Symbols versioned under `LIBPINYIN` | loads and runs clean, the pin's shape |
| Version definitions present, symbols unversioned | **hard failure**: `version 'LIBPINYIN' not found` |

rustc always gives a cdylib its own anonymous version script, and a second, named script cannot be combined with it.
GNU ld rejects the pair.
rust-lld accepts the definitions but does not reassign the symbols, which gives the third shape.
So the cargo-built cdylib has no version script and has the first shape.
On Linux, the [packaging link](#export-gate) gives the shipped library the second shape.
`libzhuyin.so.15` uses `LIBZHUYIN` and its 52 symbols the same way.

**Symbol scope.** The shipped library exports every symbol in its `.ver` script and nothing else.
The Rust decision queries of the fuzz targets compile only with [`--cfg fuzzing`](testing/upstream-test-coverage.md#engine).
The fault injection code compiles only in the tests of `oxpinyin`.
Shipping builds contain neither.

## Export gate

On Linux and macOS, `just abi` checks the drop-in promise for symbols with `check_exports` in `tools/dev/abi.py`.
It proves that the set of exported `pinyin_*` / `zhuyin_*` symbols is exactly the pin's version script, with nothing missing and nothing extra.
The version scripts are `capi/libpinyin.ver` and `zhuyin-capi/libzhuyin.ver`, both checked in verbatim from the pin ([ABI scope](findings/compatibility-policy.md#scope)).
It also proves that no other symbol leaks.
No symbol in a version script is feature-gated.

On Windows, `just abi` checks the allocation registers against the headers and version scripts.
On Linux and macOS, setting `OXPINYIN_CAPI_SO` and `OXPINYIN_ZHUYIN_SO` selects the two files for the export check.
On Linux the sanitizer job runs the gate against the development cdylibs by default. It checks their exported names.
On macOS, the gate stages each library without an override in a temporary directory using `just packaging install --prefix=/usr/local`, `--release --locked` and the cell's backend features.
It checks the relinked `lib<name>.15.0.0.dylib`. The nightly `test-macos` job runs this check.

The cxx bridges of the tkrzw and Kyoto Cabinet backends link the `cxx` crate.
Its Rust runtime defines `#[export_name]` symbols (`cxxbridge1$slice$*`, `cxxbridge1$string$*`, `cxxbridge1$exception`, ...), and each bridge defines its own (`oxpinyin$tkrzw$cxxbridge1$*`).
rustc lists every such upstream symbol as a C-level export of a `cdylib`, so without a countermeasure the cargo-built cdylibs export the whole runtime.
The `pinyin_*` and `zhuyin_*` symbols come from the capi crates' own object files; the cxx symbols come from dependency archives, the rlibs.

For plain Cargo builds of the Linux cdylibs, both capi build scripts set the SONAME.
With the `tkrzw` or `kyotocabinet` feature enabled, they also pass `-Wl,--exclude-libs,ALL`.
GNU ld then gives hidden visibility to every symbol defined in an archive: the rlibs and the static library of the bridge.
rustc's anonymous version script cannot override that visibility, and the capi crates' own symbols are not affected.
When cargo-c enables `capi`, the build scripts emit only the `DT_RELR` link argument ([build and runtime dependencies](#build-and-runtime-dependencies)).

On Linux, `tools/dev/packaging.mk` requests only the staticlib from cargo-c, for `just packaging install` and the release recipes alike.
Its build step runs `cargo cinstall` into a scratch stage, so the Rust code compiles once: cargo-c 0.10 fingerprints the C crate differently for `cbuild`, for `cinstall` and for each destdir.
It links the shared object from the staged archive with the crate's `.ver` script, `-Wl,-z,defs` and, for a glibc C compiler, `-Wl,-z,pack-relative-relocs`.
The link also passes the environment's `LDFLAGS`, split as a shell splits them, after its own flags and before the archive and the libraries, as automake orders `$(AM_LDFLAGS) $(LDFLAGS)`.
The distribution supplies its linker hardening there; the link adds none. Because `LDFLAGS` follow the link's own options, they can override one, as `-Wl,-z,nopack-relative-relocs` does.
The shipped library therefore carries the pin's symbol versioning, and the script's `local: *` excludes every other symbol.
The build step verifies the exact export set, each export's version tag and the SONAME against the `.ver` list before it keeps the shared object.
The install step copies the staged archive and headers, the linked object and the `.pc`, and creates `lib<name>.so` and `lib<name>.so.15` as symlinks to `lib<name>.so.15.0.0`.

On macOS, the Apple linker rejects `--exclude-libs`, cannot combine nonempty exported and unexported lists, and takes the union of two exported lists.
A second list on rustc's cdylib link would therefore add exports, not restrict them.
`-load_hidden <archive>` gives every symbol of an archive hidden visibility, even one that an exported list names, but only when it precedes or replaces the archive's plain path, and rustc places `-C link-arg` arguments after the rlibs, so a build script cannot use it.
The cargo-built cdylibs therefore carry the cxx symbols on macOS, and the gate does not check them.
The gate reuses the packaging relink rather than a second link path.
The rejected alternative, a development link of the cargo artifacts with rustc's export list, the capi crate's rlib force-loaded and its staticlib `-load_hidden`, would catch an undeclared export of the capi crate on macOS as `--exclude-libs` does on Linux, but it is a macOS-only link recipe beside `relink_darwin`; the Linux development gate covers that check.

`just packaging install` relinks the installed macOS dylib from the cargo-c staticlib (`relink_darwin` in `tools/dev/packaging.py`) under one `-exported_symbols_list`, derived from the `.ver` globals with a `_` prefix on each name.
The restriction holds for every archive symbol, including the transitive `#[export_name]` symbols.
Before the atomic replacement, both `nm -gU` and the export trie (`dyld_info -exports`) must equal the `.ver` set.
`nm -gU` covers all external defined types, including data, absolute and weak symbols.
The replacement keeps cargo-c's install name, compatibility and current versions, architecture and deployment target.
The macOS build targets the macOS version of the machine that builds it.
`just packaging install` sets `MACOSX_DEPLOYMENT_TARGET` from `sw_vers -productVersion` for cargo-c, unless the environment already sets it, and the relink keeps the deployment target that cargo-c's dylib records.
The installed native dylib must then load and resolve its entry point.

## Function layout

The compiler and linker control function layout. oxpinyin does not keep function-order policies or enforce function placement.
Source, dependency and toolchain changes need no policy regeneration.
The project adds no PGO, BOLT, linker call-graph sorting or other layout system.

Linux uses the [versioned link](#export-gate).
macOS uses the export-controlled relink described in [Export gate](#export-gate); `just packaging install` then loads the replaced file with `dlopen` and looks up `pinyin_init` or `zhuyin_init`, and fails if either step fails.
On macOS, install with `--prefix=/usr/local` or another non-system prefix. A `/usr` prefix gives the dylibs `/usr/lib` install names, which macOS reserves for its shared cache; the link then fails with "Shared cache eligible dylib cannot link to ineligible dylib" against a library outside the shared cache, such as Homebrew's tkrzw.
A target whose architecture differs from the running process's (`--target x86_64-apple-darwin` on Apple silicon) is not loaded: the install prints one line saying the load check was skipped.
The load check catches a dylib that dyld refuses, such as one with a misaligned `LINKEDIT` string pool.
The release profile keeps fat LTO and one codegen unit.
Export verification, backend identification, artifact provenance, input-digest checks and runtime compatibility checks apply.
A layout change must preserve exported symbols, symbol versions, the C ABI, outputs and data files.

## Shipping-library sizes

[Constitution §2](constitution.md) requires the stripped sizes of the shipping libraries in each change that affects them.
The `shipping-sizes` job in `.github/workflows/ci.yml` produces them; [verification rule 5](runbooks/verification.md#5-local-test-gate) states how a PR reports them.

**When the job runs.**
It runs on every pull request and push to main.
`ci-aggregate` requires it on every pull request.

**What it builds.**
For the PR head and for its base, the job exports the commit with `git archive`.
It builds each facade with `just packaging install` and the release recipe on Kyoto Cabinet, the cell that Linux CI selects (`CI_LINUX_CELL` in `tools/dev/cell.py`), without extra features.
It copies `libpinyin.so.15.0.0` and `libzhuyin.so.15.0.0`, strips each copy with `strip --strip-unneeded`, and counts its bytes.
It then checks that the stripped library exports exactly the symbols of its version script, `libpinyin.ver` or `libzhuyin.ver`, and no `oxpinyin_*` symbol.
It writes a table to the job summary: base bytes, PR bytes, difference and ratio for each library.
A failed build, install or export check fails the job.
A size increase does not fail the job: §2 requires a report, not a limit.

The PR side builds the PR head, not the merge ref; a push compares its head
with the preceding pushed revision.
Both sides build from the same source path, with the same path remapping, in one shared target directory.
A path therefore never changes a byte, and the dependencies compile once.
The job restores no shipping-size cache: each run builds both libraries from
source and publishes no size record.

**Reproduce the table locally.**
The recipe is Linux-only.
It runs on Linux, on committed work, on Kyoto Cabinet, the cell that Linux CI selects ([verification rule 10.2](runbooks/verification.md#10-ci-merge-conditions)):

```bash
just packaging sizes run --base origin/main
```

`run` rebuilds the base commit and `HEAD`, then prints the same table.
`--work DIR` and `--target DIR` keep the build directories.
The local command is for debugging a CI failure, not for collecting sizes for a PR.

## Cutting a release

Publishing a GitHub release runs `release-packages.yml` ([release artifacts](#release-artifacts-release-packagesyml)).
A release is tagged when these conditions hold:

1. `main` is green on `CI` and on every job of the last `verify-nightly`.
2. `verify-nightly.yml` ran on the release commit, and its macOS, Windows, fuzz soak and overflow jobs passed there ([verification rule 10](runbooks/verification.md#10-ci-merge-conditions)). A green run of another commit does not count.
3. The ABI gate passed on the tip: the Linux sanitizer job runs `just abi` over the exports, the C++ header consumers and the allocation registers.
4. The frozen pins are unchanged since the last verified run, or they are verified again ([goldens and pins](runbooks/goldens-and-pins.md)).
5. The [version streams](#the-four-version-streams) agree: the drop-in identity is the pin's libpinyin version, and the crate version is the workspace's `0.x` lockstep.

The crates.io pre-release is a separate step. From the merged release commit, `cargo publish --dry-run -p oxpinyin -p oxpinyin-capi -p oxzhuyin-capi` runs first, then the same command without `--dry-run`.
That commit is tagged, and a GitHub release is published for the tag, marked as a pre-release when the tag has a pre-release suffix.
The three `.crate` archives omit the `#[cfg(test)]` files (negated `include` patterns in each manifest), and the `rust` job of CI builds each archive.

To debug a lane locally, run it in its distribution's build image from a clean checkout, with the distribution's `cargo`, `git` and uv. The recipe step needs the network; the build does not. The recipe archives `HEAD`, so commit first.

```sh
just packaging release-recipe debian tkrzw <version> "$PWD/build"
apt-get build-dep ./build/oxpinyin-<version>
(cd build/oxpinyin-<version> && dpkg-buildpackage -b -uc -us)

just packaging release-recipe fedora kyotocabinet <version> "$PWD/build"
dnf builddep build/SPECS/*.spec
rpmbuild --define "_topdir $PWD/build" -bb build/SPECS/*.spec

just packaging release-recipe arch kyotocabinet <version> "$PWD/build" \
    --data=<downloaded libpinyin package> --data-version=<its version>
(cd build && makepkg)  # as an unprivileged user, with the PKGBUILD's dependencies installed
```

Without `--data`, the Arch package cannot init on the system it replaced. `just packaging release-version` gives each distribution's `<version>` for a release tag.
After a release, the assets and checksums are checked, and a distro data change or a new package dependency is recorded in [tkrzw distro compatibility](findings/tkrzw-distro-compat.md) or on this page.

## Release artifacts (`release-packages.yml`)

Every published GitHub release triggers `.github/workflows/release-packages.yml`.
The workflow builds drop-in packages for the three distribution families and attaches them, with a `SHA256SUMS`, to the release with `gh release upload`.
Every pull request to `main` runs the workflow as a dry run that stops before the upload ([cutting a release](#cutting-a-release)).

Each lane builds on the rolling branch of its distribution: Debian testing, Fedora Rawhide and Arch.
Fedora's lane uses `fedora:rawhide`, not `fedora:latest`, which is the current stable release.

Each lane builds under the ONE store backend whose model format encodes that distribution's own `libpinyin` data.
The drop-in therefore reads the data already on the system:

| lane | image | backend | because |
|---|---|---|---|
| Debian | `debian:testing` | tkrzw | Debian testing (forky) ships libpinyin 2.11.92 on Tkrzw (`libtkrzw1t64`); the packages therefore do not support stable (trixie), whose libpinyin 2.8.1 uses BerkeleyDB |
| Fedora | `fedora:rawhide` | kyotocabinet | Fedora's libpinyin still links KyotoCabinet (`kyotocabinet-libs`) |
| Arch | `archlinux:base-devel` | kyotocabinet | Arch's libpinyin still links KyotoCabinet |

Each lane builds in its distribution's build image: `debian:testing`, `fedora:rawhide` with mock's `@buildsys-build` group, and `archlinux:base-devel`.
It builds with its distribution's own `rustc`, `cargo` and cargo-c, and with no rustup.
`just packaging release-recipe <distro> <backend> <version> <outdir>` writes the recipe: `debian/`, an rpm spec or a PKGBUILD.
It refuses a backend whose format is not that of the distribution's model data: Debian has a tkrzw recipe only, Fedora and Arch a kyotocabinet recipe only.
On Arch it requires `--data=<package>`, the downloaded libpinyin package whose model directory the PKGBUILD installs, and takes an optional `--data-version=<version>`, which the package description records.
It also writes the source: the committed tree, the crates that `cargo vendor` stores, and a source replacement that makes cargo use them offline.
Fedora and Arch keep it as one archive. Debian gets the extracted tree, with `debian/` in it, where `dpkg-buildpackage -b` runs.
The repository's Python runs only there and in the install gates, never inside the build.
The distribution's own tool installs the recipe's build dependencies (`apt-get build-dep`, `dnf builddep`, pacman).
Its own driver builds the binary packages: `dpkg-buildpackage -b`, `rpmbuild -bb` and `makepkg`.
cargo runs with `--frozen` and no network.
Each recipe builds and installs through `tools/dev/packaging.mk` ([Debian recipe](#debian-recipe), [Fedora recipe](#fedora-recipe)); the PKGBUILD runs it from `build()` and `package()`.
cargo-c's ordinary `--no-default-features --features <backend>` selects the backend for both crates.
cargo-c forwards both flags to `cargo build`, because its subcommands register cargo's full set of feature arguments.

Each lane builds with its distribution's own build flags, as its driver sets them:

- Debian: dpkg-buildflags with `hardening=+all`;
- Fedora: the flags of the spec's `%build` and `%install`;
- Arch: `makepkg.conf`, with makepkg's default `debug` and `lto` options.

Each install gate fails when the installed `libpinyin.so.15` or `libzhuyin.so.15` has no `BIND_NOW`.
The Debian lane checks the runtime and development packages with lintian's md5sums tags before it installs them.
Each driver strips the libraries and builds its debug packages as it does by default. Only the main packages are attached to the release.
The workflow sets no `RUSTFLAGS`, for two reasons. Fedora's `%build` keeps an inherited value in place of its own. A distribution `rustc` newer than the pinned toolchain must not fail the build on a new lint.

Every package takes over the distribution's libpinyin and libzhuyin **in their entirety**:

- the same sonames and the same pkg-config names;
- versioned Provides at the pin's libpinyin version (`just packaging pc-version`; 2.11.92);
- Conflicts/Replaces (deb), Obsoletes (rpm) or `conflicts=` (pacman) on the originals.

The packages are:

- Debian: `oxpinyin-libpinyin15-<backend>` and `-dev`, which correspond to libpinyin15 and libzhuyin15 and their -dev packages.
  They provide the same virtual packages as those: `libpinyin` and `libzhuyin`, and `libpinyin-dev`.
  Both are `Multi-Arch: same`, as the originals are.
  The runtime package ships the `shlibs` lines of `libpinyin15` and `libzhuyin15`, so a package built against `-dev` depends on those names, not on the oxpinyin package.
  The `-dev` package does not take the place of `libpinyin-common-dev`, which holds only `novel_types.h` and `pinyin_custom2.h` (`debian/libpinyin-common-dev.install` of libpinyin 2.11.92-1).
  Debian's `libpinyin15-dev` depends on that package for those headers, and `-dev` does the same.
  The recipe leaves both headers out of the `-dev` payload (`debian/not-installed`); the RPM and Arch packages ship them.
  `-dev` depends on `libpinyin-common-dev (>= <pin version>), libpinyin-common-dev (<< <next micro version>)`, built from the pin version, so the headers match the pin.
  Debian's own `libpinyin15-dev` states `libpinyin-common-dev (= ${source:Version})`.
  The pin version does not fix Debian's revision, so the range allows any revision of the pin's upstream version.
  dh_shlibdeps computes Depends from the shipped ELF, so the t64-era names (`libglib2.0-0t64`, `libtkrzw1t64`) resolve on the suite that the build runs on.
  The `-dev` package depends on the matching runtime package and on `libglib2.0-dev` for the GLib headers that `pinyin.h` and `zhuyin.h` include.
- Fedora: `oxpinyin-libpinyin-<backend>` and `-devel`, which correspond to libpinyin and libpinyin-devel.
  rpm's dependency generator emits the soname Provides (`libpinyin.so.15()(64bit)`, `libpinyin.so.15(LIBPINYIN)(64bit)`) and the backend Requires automatically.
  Obsoletes performs the swap; Conflicts cannot, because a package may not conflict with a name it provides.
  The Obsoletes bound is the next upstream version, so every Fedora build of the pin version is obsoleted.
  The packages also provide the architecture-qualified names that Fedora's own packages provide (`libpinyin%{?_isa}`, `libzhuyin%{?_isa}`, `libpinyin-devel%{?_isa}`).
  `-devel` carries no static archives ([static libraries](#static-libraries)).
- Arch: one `oxpinyin-libpinyin-<backend>` package, because Arch ships libpinyin undivided.
  makepkg versions its soname Provides from the built libraries (`libpinyin.so=15-64`).
  The workflow downloads Arch's libpinyin package, and the PKGBUILD installs its model directory as `/usr/lib/libpinyin/data`.
  The description records the origin package version, because Arch's data (2.10.x) is older than the pin version (2.11.92) that the library provides.
  The package installs each linked crate's licence files under `/usr/share/licenses/<pkgname>/`.
  Its `license` array also covers the Rust standard library, under Apache-2.0, with the election named in a comment above it and the text installed as for Fedora.
  Its existing `glib2` dependency already includes the GLib headers.

Data: Debian and Fedora keep `libpinyin-data`.
It is a separate package on those distributions and stays installed through the takeover.
Each oxpinyin runtime package requires `libpinyin-data` with a minimum version set by the distribution's most recent switch to the matching backend.
Arch has no data package: the model is inside the libpinyin package that the takeover removes.
So the Arch lane downloads that package (`pacman -Sw`) and ships its `usr/lib/libpinyin/data` inside the oxpinyin package.
These are the same KyotoCabinet-format files, under the same licence, at the same path, `${pkgdatadir}/data`.

At the end, each CI lane installs the distribution's own libpinyin, libzhuyin and development packages into its build container.
It then INSTALLS its own packages over them with the distribution's normal install command, with `libpinyin-data` on Debian and Fedora.
The originals must be gone afterwards and our packages installed.
It then runs the gates against `/usr`:

- our packages answer to every name that the originals answered to: their package names and each of their Provides;
- our `libpinyin.pc` and `libzhuyin.pc` are the distribution's own files, with the pin's version in place of the distribution's (Arch's libpinyin is older than the pin);
- the five pkg-config reads that real consumers perform;
- a C compile/link/run;
- `just packaging check-installed`: the export set, the default version (`@@` and the node) of each export, the SONAME, and the binary version in `<libdir>/pkgconfig/<library>.pc` of each installed library, and the `libtkrzw` that the smoke programs load, against `OXPINYIN_TKRZW_LIBRARY` (the Debian lane sets it to the dpkg-owned `libtkrzw.so.1` that its package depends on). On the tkrzw backend a program that loads no `libtkrzw` fails;
- a real `pinyin_init`/`zhuyin_init` on `$(pkg-config --variable=pkgdatadir libpinyin)/data`, which must return a context.

A release therefore never attaches a package that does not replace the distribution's packages, does not answer as libpinyin/libzhuyin, or cannot open the system's model.
