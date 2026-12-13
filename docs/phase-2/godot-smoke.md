# Godot GDExtension 冒烟工程

播放器、会话和导入插件另见 [Godot 原生 API](godot-api.md)。

打开 `godot/project.godot` 可以运行同一组 GDScript 断言。`Ktory.version()` 返回扩展 crate 的版本，`Ktory.lint(source)` 直接调用 Rust 核心并返回诊断 JSON。场景检查合法脚本得到空数组，跳转到不存在的章节得到带行号、严重度和目标名的诊断。全部通过才会显示并打印 `KTORY_SMOKE_OK`。验证无界面导出包时也要匹配该标记，单看引擎退出码可能漏掉脚本加载错误。

## 版本与兼容边界

| 工具 | 本轮固定或实测的版本 |
| --- | --- |
| Godot 编辑器与导出模板 | 本机 Steam 标准版 `4.7.2.stable.official.ed1daf0bf` 与同版本 release 模板 |
| Rust 原生目标 | 工作区的 `1.99.1`，构建启用 `--locked` |
| godot-rust | 精确固定 `godot = 0.5.5`，生成绑定使用 `api-4-2` |
| 桌面交叉编译 | llvm-mingw `20261202`（UCRT），Zig `0.14.1`（x86_64 glibc 2.28 目标）|
| Android | NDK r29（`29.0.14206865`），扩展链接 API 24，SDK Build Tools `36.1.0`，JDK 17 |
| Apple | Xcode 27.2，iOS 27.2 模拟器 |
| Web | Rust `nightly-2026-05-01` + `rust-src`，emsdk `4.0.20`，目标 `wasm32-unknown-emscripten` |

同一份 macOS 扩展在 Godot **4.2-stable** 和 **4.7.2** 均已加载。原生扩展最低声明为 4.2，4.0 和 4.1 低于此边界。单线程 Web 导出从 Godot 4.3 开始提供，本轮验证的 Web 模板版本为 4.7.2。升级绑定时要同时重跑 32 位目标。实测 0.5.6 时，Android armv7 与 wasm32-unknown-emscripten 均在依赖的 `RustVariant` / `OpaqueVariant` 布局断言处编译失败（E0080）。固定 0.5.5 后两者均已编译通过，浏览器已运行导出包。[绑定兼容规则](https://godot-rust.github.io/book/toolchain/compatibility.html) · [Godot Web 导出说明](https://docs.godotengine.org/en/stable/tutorials/export/exporting_for_web.html)

## 构建与导出

在仓库根目录执行。先在 Godot 中安装与编辑器完全匹配的导出模板。将 `GODOT` 设为标准版 Godot 可执行文件。先构建当前编辑器所在平台的扩展并导入工程，再构建需要导出的目标。脚本将库放在 `godot/addons/ktory/bin/`，该目录和 `artifacts/` 均为本机构建产物。

```sh
# 在 Mac 上准备原生目标，按需选择
rustup target add aarch64-apple-darwin x86_64-apple-darwin
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
rustup target add x86_64-unknown-linux-gnu x86_64-pc-windows-gnullvm

python3 scripts/build-godot.py macos
python3 scripts/stage-godot-samples.py
python3 scripts/check-godot.py "$GODOT"
"$GODOT" --headless --path godot --quit-after 120
```

随后用 `python3 scripts/build-godot.py <平台>` 构建各目标的扩展。Windows 原生构建默认用 MSVC。在 Mac 上交叉编译 Windows 时，把 `CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER` 指向 llvm-mingw 的 `x86_64-w64-mingw32-clang`。脚本静态链接 CRT，打包后的 DLL 可在干净的 Wine 环境加载。Linux 在 x86_64 GNU 主机上可直接构建。在 Mac 上将 `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER` 指向一个可执行脚本，执行 `exec zig cc -target x86_64-linux-gnu.2.28 "$@"`。

Android 要设置 `ANDROID_NDK_HOME`，并在 Godot 编辑器设置中配置 Android SDK 和 JDK 的路径。iOS 构建需要选中安装有 iOS SDK 的 Xcode。Web 构建需要激活与模板匹配的 emsdk。

```sh
rustup toolchain install nightly-2026-05-01 --profile minimal --component rust-src
# 在 emsdk 安装目录执行，然后回到仓库根目录
./emsdk install 4.0.20
./emsdk activate 4.0.20
. ./emsdk_env.sh
```

```sh
for platform in windows linux android ios web; do
  python3 scripts/build-godot.py "$platform" || exit 1
done
out="$PWD/artifacts/godot/exports"
mkdir -p "$out"/{windows,macos,linux,android,ios,web}
"$GODOT" --headless --path godot --export-release Windows "$out/windows/Smoke.exe"
"$GODOT" --headless --path godot --export-release macOS "$out/macos/Smoke.app"
"$GODOT" --headless --path godot --export-release Linux "$out/linux/Smoke.x86_64"
"$GODOT" --headless --path godot --export-release Android "$out/android/Smoke.apk"
"$GODOT" --headless --path godot --export-release iOS "$out/ios/Smoke.xcodeproj"
"$GODOT" --headless --path godot --export-release Web "$out/web/index.html"
```

## 2026-12-06 导出与运行记录

| 平台 | 已导出 | 实际运行冒烟场景的环境 |
| --- | --- | --- |
| macOS Universal | arm64 + x86_64 的应用与 dylib | Apple Silicon 原生、Rosetta x86_64 分别通过 |
| Windows x86_64 | EXE、PCK、DLL | Wine Staging 11.23 通过 |
| Linux x86_64 | ELF、PCK、SO | QEMU 用户态与 Debian 12 glibc 2.36 通过 |
| Android | APK 内含 arm64-v8a、armeabi-v7a、x86_64 三份 SO | 用本地调试密钥签名副本，安装到 API 35 ARM64 模拟器，logcat 出现成功标记。另两个 ABI 已核对包内库 |
| iOS | 真机 arm64 静态库、模拟器 arm64 + x86_64 静态库，打成 XCFramework 并由 Godot 导出 Xcode 工程 | 真机 arm64 应用和 x86_64 模拟器应用链接通过。补齐引擎切片后，arm64 iPhone 18 Pro 模拟器显示成功标记。真机未运行 |
| Godot Web | HTML、PCK、Godot 主模块与动态模块、扩展 `ktory_gdext.wasm` | Chrome 经本地 HTTP 加载，控制台报告 Emscripten 4.0.20、单线程、GDExtension 和成功标记 |

## Web 动态链接

`Web` 预设打开 `variant/extensions_support` 并关闭 `variant/thread_support`，对应本机模板 `web_dlink_nothreads_release.zip`。Rust 侧同时启用 `experimental-wasm` 和 `experimental-wasm-nothreads`，由 Emscripten 以 `SIDE_MODULE=2` 链接。构建脚本固定 nightly、用 `-Zbuild-std=std,panic_abort` 重建标准库并对齐异常处理与符号可见性。Reader 的 `wasm32-unknown-unknown` 模块使用独立的 Wasm ABI。两条链路共用 `ktory-core`。[godot-rust Web 工具链](https://godot-rust.github.io/book/toolchain/export-web.html)

执行 `python3 -m http.server --bind 127.0.0.1 --directory artifacts/godot/exports/web 8000`，浏览器打开 `http://127.0.0.1:8000/`。单线程预设可直接用这个静态服务器验收。保留整个导出目录，否则引擎无法加载独立的扩展文件。

## iOS 模拟器模板检查

本机 4.7.2 的 `ios.zip` 在 Info.plist 中声明模拟器支持 arm64 和 x86_64，实际引擎归档只含 x86_64。Ktory 自身的模拟器静态库包含两个切片。每次导出后可在仓库根目录分别检查，再决定是否需要补编。

```sh
ios="$PWD/artifacts/godot/exports/ios"
sim=ios-arm64_x86_64-simulator
engine="$ios/Smoke.xcframework/$sim/libgodot.a"
lipo -archs "$engine"
lipo -archs "godot/addons/ktory/bin/ktory_gdext.xcframework/$sim/libktory_gdext.a"
```

当第一条只输出 `x86_64` 时，在与编辑器同版本的 Godot 源码目录执行以下命令。保留默认引擎模块，裁掉 3D/XR 的模板会缺失绑定初始化时需要的 `RenderingServer.viewport_set_use_xr`。命令只替换已导出工程里的模拟器引擎库。重新导出会重新解包模板。

```sh
# Godot 源码版本 4.7.2-stable，实测 SCons 4.10.1
scons platform=ios target=template_release arch=arm64 simulator=yes optimize=none
lipo -create "$engine" bin/libgodot.ios.template_release.arm64.simulator.a -output "$engine.universal"
mv "$engine.universal" "$engine"
lipo -archs "$engine"
```

预设中 `SMOKETEST0` 是 Godot 导出 Xcode 工程要求的占位 Team ID。下面的构建使用新的 DerivedData 目录作无签名链接。向物理设备安装时需要开发者自己的签名与描述文件。

```sh
xcodebuild -project "$ios/Smoke.xcodeproj" -scheme Smoke -configuration Release \
  -destination 'generic/platform=iOS' -derivedDataPath "$ios/build-device" CODE_SIGNING_ALLOWED=NO build
xcodebuild -project "$ios/Smoke.xcodeproj" -scheme Smoke -configuration Release \
  -destination 'generic/platform=iOS Simulator' -derivedDataPath "$ios/build-simulator" \
  CODE_SIGNING_ALLOWED=NO ARCHS=arm64 build
xcrun simctl install booted "$ios/build-simulator/Build/Products/Release-iphonesimulator/Smoke.app"
xcrun simctl launch booted ink.ktory.smoke
```
