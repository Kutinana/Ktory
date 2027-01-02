# Reader WASM 体积基线

本文保存历史测量。现行预算由[体积检查脚本](../scripts/rust-wasm-size.mjs)执行，当前交付见 [STATUS](STATUS.md)。

## D26 本地验证

加入带参数的值后，精简 Reader 的 Brotli 产物一度达到 131,840 字节。精简构建现在从共享 Unicode 表在编译期生成差值编码，每 16 段设置一个检索起点。测试逐个核对 Unicode 标量的分类。完成参数顺序校验修复后，WASM 为 322,082 字节，Brotli 11 为 130,086 字节，预算仍为 131,072 字节。完整 Core 继续使用原表。

## 历史测量

2026-12-08 在 macOS arm64 测量。优化前源码为 `049e17e`，Rust 1.99.1，Twiggy 0.8.0，Node.js 24.22.1。发布版 WASM 为 635,006 字节。保留名称的副本与发布版逐个比较了标准 WASM 段，字节完全一致。下表取 Twiggy 的浅层字节数，按发布版文件大小算占比。排行只包含函数和数据段，函数名省略 Rust crate 哈希。

| 排名 | 函数或数据段 | 字节 | 占发布版 |
| ---: | --- | ---: | ---: |
| 1 | `data segment ".rodata"` | 82,598 | 13.0074% |
| 2 | `<ktory_core::runtime::Sequencer>::load_snapshot_state` | 38,118 | 6.0028% |
| 3 | `session_invoke` | 34,216 | 5.3883% |
| 4 | `<ktory_core::runtime::Sequencer>::load_lane` | 17,445 | 2.7472% |
| 5 | `ktory_core::parser::parse_document::<false, false>` | 13,606 | 2.1427% |
| 6 | `<ktory_wasm::session::Session>::serialize_state` | 10,213 | 1.6083% |
| 7 | `<ktory_wasm::session::Session>::start` | 7,907 | 1.2452% |
| 8 | `core::fmt::float::float_to_exponential_common_shortest::<f64>` | 6,090 | 0.9590% |
| 9 | `<ktory_core::parser::Parser<false>>::localized_segments` | 5,928 | 0.9335% |
| 10 | `core::fmt::float::float_to_exponential_common_exact::<f64>` | 5,369 | 0.8455% |
| 11 | `<ktory_core::runtime::Sequencer>::process_beat_step` | 5,358 | 0.8438% |
| 12 | `ktory_core::parser::preprocess_recovering::<false>` | 5,314 | 0.8368% |
| 13 | `<ktory_core::parser::Parser<false>>::parse_step` | 5,267 | 0.8294% |
| 14 | `<dlmalloc::dlmalloc::Dlmalloc<dlmalloc::sys::System>>::malloc` | 5,207 | 0.8200% |
| 15 | `<core::iter::adapters::GenericShunt<core::iter::adapters::map::Map<core::slice::iter::Iter<ktory_core::runtime::LaneId>, <ktory_core::runtime::Sequencer>::export_snapshot::{closure#3}>, core::result::Result<core::convert::Infallible, ktory_core::runtime::RuntimeError>> as core::iter::traits::iterator::Iterator>::next` | 5,132 | 0.8082% |
| 16 | `<ktory_core::parser::Parser<false>>::parse_speaker` | 4,642 | 0.7310% |
| 17 | `session_refresh_source` | 4,636 | 0.7301% |
| 18 | `<ktory_core::runtime::snapshot_script::SnapshotScript>::resolve_cursor` | 4,126 | 0.6498% |
| 19 | `<ktory_core::parser::Parser<false>>::parse_conditional` | 3,928 | 0.6186% |
| 20 | `ktory_core::linter::lint_bound_document` | 3,896 | 0.6135% |

## .NET 兼容表与格式化

将 `dotnet_data.rs` 中的各表编码成 WASM 的小端整数布局，在发布版数据段中逐字节查找。六张表各出现一次，总计 **25,768 字节（4.0579%）**。

| 表 | 发布版字节 |
| --- | ---: |
| `UPPER` | 8,064 |
| `LOWER` | 7,872 |
| `LETTER` | 3,040 |
| `DIGIT` | 296 |
| `SECTION_NAME_CHARACTER` | 6,352 |
| `ORDINAL_UPPER_ADDITIONS` | 144 |
| `WORD`（链接时移除） | 0 |

`core::fmt` 模块名下仍有独立符号的函数合计 **15,804 字节（2.4888%）**。再计入其他类型实现 `core::fmt` trait 的独立函数，合计 **23,286 字节（3.6671%）**。这两种统计均按符号的浅层字节计量。LTO 内联到其他函数的代码及共享数据无法按符号独立归属，两组数据也无法换算成各自的 Brotli 份额。

## 构建与传输实测

| 构建 | 原始 WASM | Brotli 质量 11 |
| --- | ---: | ---: |
| 优化前发布配置 | 635,006 | 203,799 |
| 原配置加 `wasm-opt -Oz` | 567,312 | 200,589 |
| Nightly 加 `build-std` | 628,458 | 200,196 |
| 重建标准库并启用 `immediate-abort` | 572,920 | 184,848 |
| 再启用标准库 `optimize_for_size` | 543,010 | 178,078 |
| 最终构建再运行 `wasm-opt -Oz` | 487,162 | 174,984 |

初版优化比原版少 **28,815 Brotli 字节（14.14%）**，当时的 CI 门槛为 173 KiB。此阶段 Reader 与 npm、VS Code 共用全量 WASM。

独立 Reader 首屏延后请求 `onig.wasm` 以及配套 TextMate 脚本和语法。单独的 `onig.wasm` 原始大小 473,151 字节，Brotli 为 106,586 字节，首次打开编辑器时加载一次。静态构建的 `app.js` 经 Brotli 从 20,756 降到 16,016 字节，`style.css` 从 8,061 降到 6,474 字节。初版将 Reader 标志从 51,878 字节压到 24,082 字节。

## Reader 专用构建

静态 Reader 和门户以 `--no-default-features --features compact-reader` 构建。保留播放、条件求值、语言切换、时钟和单文件 Lint。npm 和 VS Code 使用默认功能集 `snapshots`、`incremental-lint` 和 `project-lint`，继续提供公开存档 API、项目 Lint、增量 Lint 与源稿热刷新。

| 优化阶段 | 原始 WASM | Brotli 质量 11 |
| --- | ---: | ---: |
| 上一版共用全量 WASM | 487,162 | 174,984 |
| 关闭 Reader 用不到的功能 | 340,222 | 132,174 |
| 紧凑浮点转换、Unicode 范围及 JSON 转义 | 317,999 | 129,753 |
| 会话命令枚举分发 | 317,752 | 129,883 |
| 本轮 npm 和 VS Code 全量 WASM | 486,836 | 175,160 |

本轮 Reader 再减少 **45,101 Brotli 字节（25.77%）**。CI 直接检查发布的 Reader WASM，要求严格小于 **131,072 字节（128 KiB）**，余量 **1,189 字节**。

精简版从二进制浮点生成十进制，并选择能往返同一 binary64 的最短精度。现有 .NET 兼容格式和边界例外保留。Twiggy 在精简版的带符号构建里找到 **0 个 `core::fmt::float` 函数**。七张 Unicode 表从同一原始数据在编译时编码，测试逐个 Unicode 标量比较范围查询和大小写映射。原发布版中实际链接的六张表用紧凑布局表示为 **11,674 字节**，包含共享的差值表。

精简版将命令名解析成枚举后分发。两处经过对照验证的 `inline(never)` 放在命令名和令牌参数解析上。精简构建中 `session_invoke` 从 19,112 降到 **18,502 原始字节**。单独加这两处内联限制后，Brotli 小 **67 字节**。

静态 Reader 只复制运行所需的绑定脚本，类型声明随 npm 和 VSIX 分发。152 × 152 的 WebP 标志为 **8,808 字节**，32 × 32 的 PNG 图标为 **2,049 字节**，合计比上版少 **34,680 字节**。压缩后的 HTML 与 WASM 绑定脚本分别为 **4,036** 和 **2,589 Brotli 字节**。

## Reader 构建后处理

以 `c43b0c24` 为基线，在 Windows 上用 Node.js 22.24.0 和仓库锁定的工具构建。下表按文件分别计算 Brotli 质量 11 的字节数，舞台资源采用仓库的 LF 换行。

| 产物 | 原始字节（前 → 后） | Brotli 字节（前 → 后） | 节省的 Brotli 字节 |
| --- | ---: | ---: | ---: |
| Reader WASM | 320,330 → 319,432 | 130,811 → 129,960 | 851 |
| 舞台脚本、样式及标签表（7 个文件） | 35,853 → 23,994 | 9,025 → 7,549 | 1,476 |

Reader 在原有 `wasm-opt` 输出上再做两轮 `--flatten --rereloop` 与体积优化。构建脚本比较三份结果的 Brotli 大小，选最小的文件，大小相同则优先保留较早的结果。npm 和 VS Code 的完整 WASM 仍只使用 `-Oz`。

静态站点在发布目录压缩舞台资源。只有 WASM 计入 128 KiB 限额，CI 继续对最终文件执行体积检查和浏览器测试。各平台构建结果可能有所差异。

## 复现

用优化前源码记录原始版和带名称的副本。打开名称会增大文件本身，归因时用发布版作为分母。

```sh
cargo install twiggy --version 0.8.0 --locked
cargo build --locked -p ktory-wasm --target wasm32-unknown-unknown --profile wasm-release
twiggy top -n 30 target/wasm32-unknown-unknown/wasm-release/ktory_wasm.wasm
CARGO_PROFILE_WASM_RELEASE_STRIP=none cargo build --locked -p ktory-wasm \
  --target wasm32-unknown-unknown --profile wasm-release --target-dir target/wasm-symbols
twiggy top -n 30 target/wasm-symbols/wasm32-unknown-unknown/wasm-release/ktory_wasm.wasm
```

用当前源码构建并检查实际发布的二进制。

```sh
(cd scripts/reader-tools && rustup toolchain install && npm ci)
pnpm --dir src/Ktory.VSCode install --frozen-lockfile
node scripts/build-reader.mjs
node scripts/rust-wasm-size.mjs artifacts/reader/wwwroot/ktory_wasm.wasm
```
