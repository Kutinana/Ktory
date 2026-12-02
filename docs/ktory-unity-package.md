# Ktory Unity 包接入

## 三层职责

- **Ktory.Core**：解析、剧情执行、语言回退、播放头和逻辑时钟。不依赖 Unity。
- **Ktory.Unity**（2022.3+）：`KtoryPlayer` 统一管理播放、Main 输入、打印完成、显示寿命、时钟采样和会话令牌。无 UI 或输入系统依赖；Play Mode 自动注册到 **Window → Ktory → Debugging**。
- **Minimal UI**：Package Manager → Ktory for Unity → Samples → Import。模板复制到项目 Assets/Samples 后归项目维护，可以改 prefab、样式、输入或资源处理；升级包不应覆盖项目自己的改版模板。

## 最快接入

1. 项目安装 uGUI、TMP（2022.3 使用 TMP 3.0.x；Unity 6 使用 uGUI 2.x），导入 TMP Essential Resources，并给需要的语言配置字体及 fallback。
2. 把模板的 `MinimalUI.prefab` 放入场景（已有 EventSystem 时可用已有输入模块）。将导入的 .ktr TextAsset 指定为 Player 的 script；入口空为根段，主语言空跟随剧本，副语言空关闭。设置 `playOnStart` 或由游戏显式调用 `Play()`。
3. 通过 Create → Ktory 创建 Portrait Set 和 Audio Set，按脚本中的 ID／文件名绑定 Sprite 和 AudioClip。配置 handler 的资源表。BGM 与歌词的 `music.position` 来源使用同一 AudioSource。
4. “Continue”、Space／Enter 交给 `Advance()`；不需要在 UI 调用 Core Step。选项按钮只能调用展示时取得的提交回调；`Stop()` 或重新播放会使旧回调失效。

## 接自己的 UI

在项目程序集引用 Ktory.Unity 和 Ktory.Core，继承 `KtoryLinePresenter`、`KtoryChoicePresenter`、`KtoryTagHandler`、`KtoryClockSource` 中需要的基类，绑定到 player。文字使用各自语言的结构化 Segments（literal 片段不能解析为富文本）。打印完成由 presenter 的 Tick 单次报告；RevealImmediately 和 Refresh 不应重播入场。默认辅助 presenter（空 trackName）共享一个显示位置，最后送达的语句占用它；多个独立显示位置请分别配置。未配置的辅助轨仍执行。

标签 handler 在 Core 同步派发时执行，不能在回调里重入播放命令。由于 Core 此时尚未构造新拍的 TextPayload，context 的 CurrentPayload 是派发时可见的当前值，可能为空或上一拍；随后 OnBeat 收到本拍完整载荷（即使没有标签），适合按拍清理立绘等状态。切语言不会重新派发标签。固定等待／duration 已开始的计时不重置；换语言立即显示全文，若原本正在打印，则从此次显示完成开始停留。

时钟返回 null 表示无值，不用 0 代替；`manualTick = true` 后每次显式 Tick 相当于一帧。自然结束触发 Completed，但末句显示及 duration 仍可继续；Stop 清理显示及资源处理器。

## 仓库测试工程

在仓库根目录运行：

```powershell
powershell -File scripts/unity-sandbox.ps1 -Test All
```

默认使用 Unity Hub 的 2022.3.62f3，可用 `-UnityVersion` 指定其他 2022.3 版本。Unity 6（6000.6.0f1）已用工程副本验证通过；Unity 6 打开时会把 TMP 迁入 uGUI 2.x 并改写清单，所以要在副本上验证，不要直接用 Unity 6 打开本工程。不传 Test 只生成工程；EditMode、PlayMode 可分别执行。脚本暂存 UPM 包、导入模板和唯一来源的剧本/音乐、生成 ReaderSample 场景，不发布包。若系统安装了 Noto Sans JP / Source Han Sans CN 的 Regular OTF，则生成相应的本地 TMP 字体资源；否则请自行配置支持中日文的字体。

打开 `unity/Sandbox`，载入 `Assets/ReaderSample/Generated/ReaderSample.unity`，点 Play。测试 XML 与日志位于 `artifacts/unity/`；Generated 和导入的 Samples 都不入库。Unity 必须能正常获取许可证、使用图形设备。
