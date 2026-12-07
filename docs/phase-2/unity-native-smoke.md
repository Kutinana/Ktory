# Unity Rust 原生插件与运行时验收

2026-12-07 在源提交 `42bee8f` 加本次工作区改动上验证。Sandbox 的同一 C# 入口读取 Rust 核心版本，检查 `: 海` 返回空数组，并检查 `: 海\n-> Missing港` 返回第 2 行的 `KTR_E004` 错误。每次调用都将结果复制为托管 UTF-8 字符串，在 `finally` 中把原始缓冲区交回 Rust。

## 5.1 空壳冒烟

| 目标 | 插件 | 已取得的证据 |
| --- | --- | --- |
| macOS Editor | Universal dylib，arm64 + x86_64 | Apple Silicon 上 Unity 6000.6.9f1 打印版本、诊断和 `KTORY_NATIVE_SMOKE_OK OSXEditor` |
| Windows x86_64 | DLL | 已交叉编译，PE 导出表包含三个入口。用户已在 Windows Editor 复验通过 |
| Linux x86_64 | SO | 已交叉编译并核对 ELF 架构与三个动态导出符号 |
| Android | arm64-v8a、armeabi-v7a、x86_64 各一份 SO | NDK r29、API 24 编译通过，已核对三份 ELF 架构与导出符号。Linux 和 Android 的 Unity Player 运行待验 |
| iOS device arm64 | 静态 `libktory_ffi.a`，P/Invoke 使用 `__Internal` | Unity 6000.6.9f1 导出后，Xcode 27.2 完成无签名 Release 链接。最终 `UnityFramework` 定义三个 Rust 符号。真机运行待验 |
| WebGL，2022.3.62f3 | 静态 `libktory_ffi.a`，Emscripten 3.1.8-git | Chrome 158 的 Unity Player 打印版本、诊断和成功标记 |
| WebGL，6000.6.9f1 | 同一份静态库，Emscripten 4.0.20-git | 同一浏览器在 Unity 6 Player 中通过相同断言 |

两个 WebGL Development Player 都用了 SHA-256 为 `79fb715310c0e8f09db0b25d534fd7c2ed766977587941faba4065f2cf190191` 的归档。当前冒烟选择静态链接。升级 Rust、Unity 补丁版或切换 Web 构建设置时，用同一份新归档重跑两个 Player。[Unity 对 Emscripten 版本兼容性的说明](https://docs.unity3d.com/2022.3/Documentation/Manual/webgl-native-plugins-with-emscripten.html)

## 5.2–5.3 运行时与 UPM

本地包版本为 `0.1.0-preview.4`。以下结果对应新的运行时和项目级 lint。Windows 用户反馈对应上表中的 5.1 空壳。

| 验收项 | 运行结果 |
| --- | --- |
| Rust C ABI | 9 项测试通过。覆盖失效句柄、非法 UTF-8、空 tick、快照往返、语言热切、外部时钟重置、调试投影、末句隐藏及替换旧句。手动等待的常规空帧通过线程局部分配计数断言。 |
| Unity 6000.6.9f1 macOS | Sandbox EditMode 10/10、PlayMode 23/23。包含按工程声明导入、旧调试适配器、手工修改的公开 AST、MinimalUI 和完整 ReaderSample。 |
| Unity 2022.3.62f3 与 6000.6.9f1 WebGL | Chrome 加载两份 IL2CPP Player，在 `KtoryPlayer` 上执行播放、存档、语言热切、推进和恢复。两者使用相同的 WebGL 归档，SHA-256 为 `c295301955eb84968769b1deece9e31be203493fac75eb15d92a03d4ea8c53e7`。 |
| iOS arm64 | Unity 6 导出后，Xcode 完成无签名 Release 链接。 |
| 发布包 | Windows、macOS Universal、Linux、Android 三个 ABI、iOS 和 WebGL 共八个插件，各带平台筛选。UPM 工作流配置了 PR 构建验证和主分支发布。本次包在本地生成。 |

使用 `publish-upm.ps1 -RequireAllPlatforms -StageTo artifacts/upm/com.ktory.unity` 可检查并生成完整包。用反射对照了源提交与 Unity 编译的 Ktory.Core 程序集，原有的 716 项公开类型和成员签名均存在。保留了原有运行组件和 MinimalUI 脚本的 GUID。现有宿主可继续使用相同的 C# API 和序列化字段。[运行时 C ABI](../../crates/ktory-ffi/include/ktory.h)

## 5.4–5.5 双版本 Sandbox 与真实工程

另一台设备的真实 Unity 工程安装了本地分发的 `com.ktory.unity-0.1.0-preview.4.tgz`。用户修复项目中的 Reader 后确认工程运行正常。该工程此前没有存读档和导出记录。用户接受由本机导出的 macOS 游戏验证这两项新能力。

两个 Unity 版本各自通过 Package Manager 从 tgz 安装，在独立的 Sandbox 中运行了包内和 ReaderSample 的全部测试。

| UPM 包 | Unity Editor | EditMode | PlayMode | 导出成品运行 |
| --- | --- | --- | --- | --- |
| `preview.4` | 2022.3.62f3 | 10/10 | 23/23 | 本轮在 Unity 6 成品验收存读档 |
| `preview.4` | 6000.6.9f1 | 10/10 | 23/23 | macOS 游戏存档后退出，重启读档并改选分支。冷启动时《磷光》首句提前出现 |
| `preview.5` | 2022.3.62f3 | 10/10 | 24/24 | macOS 游戏跨进程存读档通过。开场首句出现时 BGM 播放位置为 1.920 秒 |
| `preview.5` | 6000.6.9f1 | 10/10 | 24/24 | 同一流程通过，BGM 播放位置为 2.005 秒。另一次启动成功读取 `preview.4` 写下的存档 |

《磷光》在启动音乐后等待 2 秒显示首句。Unity 6 冷启动 `preview.4` 时，第一帧传给播放器的 `Time.unscaledDeltaTime` 为 2.009 秒，此时音频采样位置仍为零。`preview.5` 从播放或读档建立会话后开始自动计时。两个版本的修订包成品均从实际音频采样位置观测首句，然后就地切换主／副语言，检查当前拍令牌、曲目与播放位置连续。新增 PlayMode 用例覆盖播放和恢复当帧的计时。

磁盘存档场景中，宿主条件启用了“开门”并禁用了“锁住”。第一次启动在选择菜单写档，提交后显示“已入内”。第二次启动从头进入，读回同一份文件后改选“等候”，显示“留在门外”。Editor 测试还覆盖调试窗口连接实时会话、语言刷新与失效的旧选项回调。

| 本地 UPM 产物 | SHA-256 |
| --- | --- |
| `0.1.0-preview.4` | `9a14be71144d44ee0fb3115ee1401225da5f8502e7a05ce1d55d705dbf22945d` |
| `0.1.0-preview.5` | `597fe249bf01457940085e0e545ffd709f478d0ab6cef81e1aeac3b882b618eb` |

两个包的解包文件差异仅有 `KtoryPlayer.cs`、对应 PlayMode 测试和 `package.json`。测试 XML、Player 日志和快照在本机 `artifacts/unity-native/acceptance/`，修订包的结果在其 `preview5/<Unity 版本>/` 下。本次组包从干净检出读取源码，复用了验收时的八个原生库和平台导入设置。已对提交树与原始 tgz 逐项核对，265 个文件的路径、字节和可执行位完全一致。

- 源提交 S 为 `8c602f2e1a3f89c4c7362cfaef745be46f209588`。
- UPM 包提交 P 为 `0c1080feb62e7fb7061ca6d322c39ab1a8050c92`，标签为 `upm-v0.1.0-preview.5`。
- Unity Git 依赖可固定为 `https://github.com/Kutinana/Ktory.git#0c1080feb62e7fb7061ca6d322c39ab1a8050c92`。

Unity 6000.6.9f1 对已验收包另做了两项句柄释放检查。直接构造的 `KtorySequencer` 脱离引用并执行 GC／终结器后，Rust 调试接口拒绝原句柄。关闭 Domain Reload 后连续两次进出 Play Mode，退出时仍持有托管引用，原生句柄也都已经失效。结果保存在本机 `artifacts/verification/single-core/handles.xml`。

## 构建原生库

在仓库根目录执行 `python3 scripts/build-unity-native.py <平台>...`，平台可选 `windows macos linux android ios webgl`。脚本将二进制和带平台、CPU、Editor OS 筛选的 `.meta` 成对写入 `src/Ktory.Unity/Runtime/Plugins/`。Sandbox 通过 `publish-upm.ps1 -StageTo` 暂存这些生成物。

- 原生目标使用工作区固定的 Rust，先用 `rustup target add` 安装相应目标。Mac Universal 需要 `aarch64-apple-darwin` 和 `x86_64-apple-darwin`，iOS 真机需要 `aarch64-apple-ios` 和 Xcode。
- Windows 原生构建需要 MSVC x64 构建工具和 `x86_64-pc-windows-msvc`。Mac 交叉构建 Windows 与 Linux 时，分别设置 `CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER` 与 `CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER`。此次使用 llvm-mingw UCRT 和 Zig glibc 2.28。[交叉工具链配置](godot-smoke.md#构建与导出)
- Android 需要设置 `ANDROID_NDK_HOME`，并安装 `aarch64-linux-android`、`armv7-linux-androideabi`、`x86_64-linux-android`。
- WebGL 使用 `rustup toolchain install nightly-2026-05-01 --profile minimal --component rust-src --target wasm32-unknown-emscripten`。脚本从源码重建标准库。原生发布配置启用 unwind，lint 可将内部 panic 转为状态码 2。WebGL 本次使用 panic-abort，内部 Rust panic 会终止 Player，输入编码错误则正常返回状态码 1。

## Windows Editor 复验

本轮交接包为 `artifacts/unity-native/Ktory-Sandbox-Windows-Editor-6000.6.9f1.zip`。解压，用 Windows x64 Unity 6000.6.9f1 打开里面的 `Sandbox`，待导入完成，点击 **Tools → Ktory → Run Rust Native Smoke**。成功时 Console 先输出 `Ktory Rust 0.1.0` 和包含 `Missing港`、`"line":2` 的 `KTR_E004` 诊断，再输出：

```text
KTORY_NATIVE_SMOKE_OK WindowsEditor Unity 6000.6.9f1
```

从源码复验可在仓库根目录用 PowerShell 执行：

```powershell
rustup target add x86_64-pc-windows-msvc
py -3 scripts/build-unity-native.py windows
./scripts/unity-native-smoke.ps1 -Target Editor -UnityVersion 6000.6.9f1
```

脚本将完整 Sandbox 和暂存包放在 `artifacts/unity-native/<UnityVersion>/<Target>/Sandbox`。每次调用都同步源码和原生插件。可用 `-UnityExecutable` 指定非 Hub 默认路径。Editor 冒烟同时检查进程退出码和日志标记。

## iOS 与 WebGL 复验

```sh
python3 scripts/build-unity-native.py macos ios webgl
pwsh -File scripts/unity-native-smoke.ps1 -Target Editor
pwsh -File scripts/unity-native-smoke.ps1 -Target iOS
ios=artifacts/unity-native/6000.6.9f1/iOS
xcodebuild -project "$ios/Player/Unity-iPhone.xcodeproj" -scheme Unity-iPhone \
  -configuration Release -destination generic/platform=iOS -derivedDataPath "$ios/DerivedData" \
  CODE_SIGNING_ALLOWED=NO build
nm -gU "$ios/DerivedData/Build/Products/Release-iphoneos/UnityFramework.framework/UnityFramework" | grep ' T _ktory_'

pwsh -File scripts/unity-native-smoke.ps1 -Target WebGL -UnityVersion 2022.3.62f3
pwsh -File scripts/unity-native-smoke.ps1 -Target WebGL -UnityVersion 6000.6.9f1
python3 -m http.server 8000 --bind 127.0.0.1 --directory artifacts/unity-native
```

浏览器依次打开本机 8000 端口下的 `/2022.3.62f3/WebGL/Player/` 和 `/6000.6.9f1/WebGL/Player/`。两个 Console 应各自出现版本、lint 诊断和带对应 Unity 版本的 `KTORY_NATIVE_SMOKE_OK WebGLPlayer`。本次两份浏览器记录分别保存在对应 `WebGL/browser.log`，Unity 构建记录在 `unity.log`，Xcode 记录在 `iOS/xcode.log`。
