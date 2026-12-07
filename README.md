# oxpinyin

oxpinyin is an idiomatic Rust rewrite of libpinyin that aims for close to bug-for-bug compatibility.

中文说明：[README.中文.md](README.中文.md)。

- It is a drop-in replacement for `libpinyin.so.15` (and `libzhuyin.so.15`) on Linux.
- It builds and runs natively on Linux x86_64, macOS arm64 and Windows x86_64 ([setup guide](docs/runbooks/setup.md)).

| Compared with libpinyin | oxpinyin |
|---|---|
| Anonymous memory after use | **18% less** |
| Resident memory (PSS) | about the same |
| Median key time | **10% less** |
| Worst key time | **17% less** |
| Choose and redraw | **11% less** |
| Start-up time | **5% less** |
| Binary size | 20% larger |

Linux x86_64. Figures and method: [docs/performance.md](docs/performance.md).

oxpinyin is based on [libpinyin](https://github.com/libpinyin/libpinyin), with the frontend ABI from [ibus-libpinyin](https://github.com/libpinyin/ibus-libpinyin).
To contribute, start at [CONTRIBUTING.md](CONTRIBUTING.md); the [roadmap](ROADMAP.md) gives the current stage.

## Install

### Storage backend

Each build has exactly one storage backend.
tkrzw is the default.
To select Kyoto Cabinet or Berkeley DB, pass the backend flags `--no-default-features --features <kyotocabinet|bdb>`.
The [backends runbook](docs/runbooks/backends.md#system-libraries) gives the system library that each backend needs.

### Rust library: `oxpinyin`

```sh
cargo add oxpinyin
```

To select another backend, add the backend flags to `cargo add`.
The API is documented on [docs.rs](https://docs.rs/oxpinyin).

### libpinyin C library: `oxpinyin-capi`

Build and install the shared library, the headers and `libpinyin.pc` from a checkout of the release tag:

```sh
just packaging install libpinyin --prefix=/usr/local
```

To select another backend, add the backend flags after `--`.
The command runs on Linux and macOS; on macOS, use a [non-system prefix](docs/packaging.md#function-layout).
It does not support Windows.
[Setup](docs/runbooks/setup.md#installing-uv-and-cargo-c) installs the tools it needs, and [packaging](docs/packaging.md) gives the install layout.

### Linux release packages

To replace only the distribution's libpinyin and libzhuyin, use the Linux release packages on [GitHub Releases](https://github.com/shenghaoc/oxpinyin/releases).

| Distribution | Backend | Distribution packages replaced |
|---|---|---|
| Debian testing | tkrzw | `libpinyin15`, `libzhuyin15`, `libpinyin15-dev`, `libzhuyin-dev` |
| Fedora Rawhide | Kyoto Cabinet | `libpinyin`, `libzhuyin`, `libpinyin-devel` |
| Arch | Kyoto Cabinet | `libpinyin` |

The Debian packages are built with tkrzw for the data of Debian testing. They do not support Debian stable, whose libpinyin 2.8.1 uses Berkeley DB.
[Packaging](docs/packaging.md#release-artifacts-release-packagesyml) gives the detail.

### libzhuyin C library: `oxzhuyin-capi`

`oxzhuyin-capi` installs the same way, with `libzhuyin` in place of `libpinyin`.
Run the command once for each library to install both.

## Licence

GPL-3.0-or-later.
