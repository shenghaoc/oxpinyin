# oxpinyin

oxpinyin 是 libpinyin 的地道 Rust 重写，目标是接近 bug-for-bug 兼容。

English: [README.md](README.md).

- 它在 Linux 上可直接替换 `libpinyin.so.15`（以及 `libzhuyin.so.15`）。
- 它在 Linux x86_64、macOS arm64 和 Windows x86_64 上原生构建并运行（[环境搭建指南](docs/runbooks/setup.md)）。

| 与 libpinyin 相比 | oxpinyin |
|---|---|
| 使用后匿名内存 | **少 18%** |
| 常驻内存（PSS） | 基本持平 |
| 按键耗时中位数 | **少 10%** |
| 最慢按键耗时 | **少 17%** |
| 选词并重绘耗时 | **少 11%** |
| 启动耗时 | **少 5%** |
| 二进制大小 | 大 20% |

Linux x86_64。数据与测量方法：[docs/performance.md](docs/performance.md)。

oxpinyin 基于 [libpinyin](https://github.com/libpinyin/libpinyin)，前端 ABI 来自 [ibus-libpinyin](https://github.com/libpinyin/ibus-libpinyin)。
参与贡献请从 [CONTRIBUTING.md](CONTRIBUTING.md) 开始；当前阶段见[路线图](ROADMAP.md)。

## 安装

### 存储后端

每次构建只启用一个存储后端。
默认后端是 tkrzw。
要选择 Kyoto Cabinet 或 Berkeley DB，请传入后端参数 `--no-default-features --features <kyotocabinet|bdb>`。
各后端所需的系统库见[后端手册](docs/runbooks/backends.md#system-libraries)。

### Rust 库：`oxpinyin`

```sh
cargo add oxpinyin
```

要选择其他后端，请在 `cargo add` 中加上后端参数。
API 文档见 [docs.rs](https://docs.rs/oxpinyin)。

### libpinyin C 库：`oxpinyin-capi`

在发布标签的检出目录中构建并安装共享库、头文件和 `libpinyin.pc`：

```sh
just packaging install libpinyin --prefix=/usr/local
```

要选择其他后端，请在 `--` 之后加上后端参数。
该命令可在 Linux 和 macOS 上运行；在 macOS 上请使用[非系统前缀](docs/packaging.md#function-layout)。
它不支持 Windows。
所需工具的安装见[环境搭建指南](docs/runbooks/setup.md#installing-uv-and-cargo-c)，安装布局见[打包文档](docs/packaging.md)。

### Linux 发布包

如果只想替换发行版的 libpinyin 和 libzhuyin，请使用 [GitHub Releases](https://github.com/shenghaoc/oxpinyin/releases) 上的 Linux 发布包。

| 发行版 | 后端 | 被替换的发行版软件包 |
|---|---|---|
| Debian testing | tkrzw | `libpinyin15`、`libzhuyin15`、`libpinyin15-dev`、`libzhuyin-dev` |
| Fedora Rawhide | Kyoto Cabinet | `libpinyin`、`libzhuyin`、`libpinyin-devel` |
| Arch | Kyoto Cabinet | `libpinyin` |

Debian 包使用 tkrzw 构建，对应 Debian testing 的数据。它不支持 Debian stable，因为 Debian stable 的 libpinyin 2.8.1 使用 Berkeley DB。
详见[打包文档](docs/packaging.md#release-artifacts-release-packagesyml)。

### libzhuyin C 库：`oxzhuyin-capi`

`oxzhuyin-capi` 的安装方式相同，只需把 `libpinyin` 换成 `libzhuyin`。
要同时安装两个库，请对每个库各运行一次该命令。

## 许可证

GPL-3.0-or-later。
