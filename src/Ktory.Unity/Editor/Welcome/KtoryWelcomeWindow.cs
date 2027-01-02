using System;
using System.Linq;
using System.Net.Http;
using UnityEditor;
using UnityEditor.PackageManager.Requests;
using UnityEditor.PackageManager.UI;
using UnityEngine;
using UnityEngine.UIElements;
using PackageInfo = UnityEditor.PackageManager.PackageInfo;
using PackageWindow = UnityEditor.PackageManager.UI.Window;

namespace Ktory.Unity.Editor
{
    public sealed class KtoryWelcomeWindow : EditorWindow
    {
        private const string PackageName = "com.ktory.unity";
        private const string Assets = "Packages/" + PackageName + "/Editor/Welcome/";
        private const string LanguageKey = PackageName + ".welcome.language";
        private static string SeenKey => PackageName + ".welcome.seen." + Hash128.Compute(Application.dataPath);
        private enum Language { English, Chinese, Japanese }
        private Language language;
        private ScrollView? scroll;
        [NonSerialized] private Font? chineseFont, japaneseFont;
        [NonSerialized] private HttpClient? checking;
        [NonSerialized] private WelcomeUpdate? result;
        [NonSerialized] private string? checkError;
        // Hot reload would otherwise construct an empty AddRequest, blocking every import.
        [NonSerialized] private AddRequest? installing;
        private bool CanInstall => installing == null && !EditorApplication.isPlayingOrWillChangePlaymode;

        [InitializeOnLoadMethod]
        private static void Initialize()
        {
            if (Application.isBatchMode || AssetDatabase.IsAssetImportWorkerProcess() ||
                EditorPrefs.GetBool(SeenKey)) return;
            // Package registration, styles and textures aren't ready inside a
            // static initializer. Wait for the first idle editor update.
            EditorApplication.update += OnEditorReady;
        }

        private static void OnEditorReady()
        {
            if (EditorApplication.isCompiling || EditorApplication.isUpdating ||
                EditorApplication.isPlayingOrWillChangePlaymode || BuildPipeline.isBuildingPlayer) return;
            EditorApplication.update -= OnEditorReady;
            if (!EditorPrefs.GetBool(SeenKey) && PackageInfo.FindForAssembly(typeof(KtoryWelcomeWindow).Assembly) != null)
                Open();
        }

        [MenuItem("Window/Ktory/Welcome", false, 100)]
        public static void Open()
        {
            if (HasOpenInstances<KtoryWelcomeWindow>())
                GetWindow<KtoryWelcomeWindow>().Focus();
            else
            {
                var window = CreateInstance<KtoryWelcomeWindow>();
                var main = EditorGUIUtility.GetMainWindowPosition();
                var size = new Vector2(Mathf.Clamp(main.width - 48, 500, 740), Mathf.Clamp(main.height - 88, 440, 620));
                window.position = new Rect(main.center - size * 0.5f, size);
                window.Show();
            }
            EditorPrefs.SetBool(SeenKey, true);
        }

        private void OnEnable()
        {
            titleContent = new GUIContent("Ktory for Unity");
            minSize = new Vector2(490, 380);
            var system = Application.systemLanguage;
            var fallback = system == SystemLanguage.Japanese ? Language.Japanese :
                system == SystemLanguage.Chinese || system == SystemLanguage.ChineseSimplified ||
                system == SystemLanguage.ChineseTraditional ? Language.Chinese : Language.English;
            language = (Language)EditorPrefs.GetInt(LanguageKey, (int)fallback);
            EditorApplication.projectChanged += Refresh;
            EditorApplication.playModeStateChanged += OnPlayMode;
        }

        private void OnDisable()
        {
            EditorApplication.projectChanged -= Refresh;
            EditorApplication.playModeStateChanged -= OnPlayMode;
            checking?.Dispose();
            checking = null;
            if (chineseFont != null) DestroyImmediate(chineseFont);
            if (japaneseFont != null) DestroyImmediate(japaneseFont);
            chineseFont = japaneseFont = null;
        }

        private void OnPlayMode(PlayModeStateChange _) => Refresh();

        private string L(string en, string zh, string ja) =>
            language == Language.Chinese ? zh : language == Language.Japanese ? ja : en;

        private static T Add<T>(VisualElement parent, T element, string style) where T : VisualElement
        {
            element.AddToClassList(style);
            parent.Add(element);
            return element;
        }

        private static VisualElement Box(VisualElement parent, string style) => Add(parent, new VisualElement(), style);
        private static Label Text(VisualElement parent, string value, string style) => Add(parent, new Label(value), style);
        private static Button ActionButton(VisualElement parent, string text, Action action, string style = "action") =>
            Add(parent, new Button(action) { text = text }, style);

        public void CreateGUI()
        {
            var root = rootVisualElement;
            root.AddToClassList("ktory");
            root.EnableInClassList("light", !EditorGUIUtility.isProSkin);
            var sheet = AssetDatabase.LoadAssetAtPath<StyleSheet>(Assets + "Welcome.uss");
            if (sheet != null && !root.styleSheets.Contains(sheet)) root.styleSheets.Add(sheet);
            root.RegisterCallback<GeometryChangedEvent>(e => root.EnableInClassList("compact", e.newRect.width < 620));
            Refresh();
        }

        private void Refresh()
        {
            var root = rootVisualElement;
            var offset = scroll?.scrollOffset ?? Vector2.zero;
            root.Clear();
            var info = PackageInfo.FindForAssembly(typeof(KtoryWelcomeWindow).Assembly);
            var header = Box(root, "header");
            Add(header, new Image { image = AssetDatabase.LoadAssetAtPath<Texture2D>(Assets + "Logo.png") }, "logo");
            var brand = Box(header, "grow");
            Text(brand, "Ktory for Unity", "title");
            var version = Box(brand, "version-row");
            var hash = info?.git?.hash;
            Text(version, (info?.version ?? PackageName) + (hash?.Length >= 7 ? "  ·  " + hash.Substring(0, 7) : ""), "version");
            var check = ActionButton(version, checking != null ? L("Checking…", "检查中…", "確認中…") :
                L("Check for updates", "检查更新", "更新を確認"), CheckForUpdates, "link");
            check.name = "check-updates";
            check.SetEnabled(checking == null);
            var languages = Box(header, "languages");
            LanguageButton(languages, Language.English, "EN");
            LanguageButton(languages, Language.Chinese, "中文");
            LanguageButton(languages, Language.Japanese, "日本語");

            scroll = Add(root, new ScrollView(ScrollViewMode.Vertical), "scroll");
            var body = Box(scroll, "body");
            UpdateStatus(body, info);
            var requirements = WelcomeRequirements.Inspect();
            Guide(body, requirements);
            var caption = Box(body, "caption");
            Text(caption, L("Templates & tools", "模板与工具", "テンプレートとツール"), "heading").AddToClassList("grow");
            ActionButton(caption, "Package Manager", () => PackageWindow.Open(PackageName), "link");
            var samples = info == null ? Array.Empty<WelcomeSample>() :
                Sample.FindByPackage(info.name, info.version).Select(sample => new WelcomeSample(sample))
                    .OrderBy(sample => sample.IsStage ? 0 : sample.IsProbe ? 2 : 1).ToArray();
            if (samples.Length == 0)
                Text(body, L("No samples found. Check Package Manager.", "未找到示例，请检查 Package Manager。",
                    "サンプルがありません。Package Manager を確認してください。"), "detail");
            else
            {
                var list = Box(body, "samples");
                foreach (var sample in samples) SampleRow(list, sample, requirements.CanCompileUI);
                if (language != Language.English && requirements.CanCompileUI)
                    Text(body, L("", "使用中文剧本时，请为预制件指定包含所需汉字的 TMP 字体。",
                        "日本語の表示には、必要な文字を含む TMP フォントをプレハブに設定してください。"), "font-tip");
            }

            var footer = Box(root, "footer");
            var site = "https://ktory.ink/" + L("en/", "", "ja/");
            Link(footer, L("Unity guide", "Unity 接入指南", "Unity ガイド"), site + "03-integration/01-unity-upm/");
            Link(footer, L("Script syntax", "剧本语法", "スクリプト文法"), site + "02-syntax/01-anchor-decorator/");
            Link(footer, "GitHub", WelcomeUpdate.Repository);
            Box(footer, "grow");
            ActionButton(footer, L("Open debugger", "打开调试器", "デバッガーを開く"), Debugging.KtoryDebugWindow.Open, "link");
            ApplyFont(root);
            if (offset.y > 0) scroll.schedule.Execute(() => scroll.scrollOffset = offset);
        }

        // The editor's Latin font can leave gaps in CJK text, even on systems
        // with full glyph coverage. Never add fonts to the project's TMP assets.
        private void ApplyFont(VisualElement root)
        {
            if (language == Language.English) return;
            if (language == Language.Chinese && chineseFont == null)
                chineseFont = InstalledFont("PingFang SC", "Microsoft YaHei UI", "Microsoft YaHei", "Noto Sans CJK SC", "WenQuanYi Micro Hei");
            if (language == Language.Japanese && japaneseFont == null)
                japaneseFont = InstalledFont("Hiragino Sans", "Yu Gothic UI", "Meiryo", "Noto Sans CJK JP");
            var font = language == Language.Chinese ? chineseFont : japaneseFont;
            if (font == null || !font.HasCharacter(language == Language.Chinese ? '为' : 'を')) return;
            var definition = FontDefinition.FromFont(font);
            root.Query<TextElement>().ForEach(element =>
            {
                if (element.text?.Any(ch => ch >= 0x3000) != true) return;
                element.style.unityFontDefinition = definition;
                // A dynamic OS face may have no matching bold atlas on first use.
                element.style.unityFontStyleAndWeight = FontStyle.Normal;
            });
        }

        private static Font? InstalledFont(params string[] candidates)
        {
            var names = Font.GetOSInstalledFontNames();
            var family = candidates.FirstOrDefault(name => names.Contains(name));
            return family == null ? null : Font.CreateDynamicFontFromOSFont(family, 16);
        }

        private void LanguageButton(VisualElement group, Language value, string name)
        {
            var button = ActionButton(group, name, () =>
            {
                language = value;
                EditorPrefs.SetInt(LanguageKey, (int)value);
                Refresh();
            }, "language");
            button.name = value.ToString();
            button.EnableInClassList("selected", language == value);
        }

        private static void Link(VisualElement parent, string title, string url)
        {
            var link = ActionButton(parent, title + " ↗", () => Application.OpenURL(url), "link");
            link.tooltip = url;
        }

        private void Guide(VisualElement body, WelcomeRequirements requirements)
        {
            var guide = Box(body, "guide");
            var steps = Box(guide, "steps");
            Text(steps, L("Quick start", "快速开始", "クイックスタート"), "heading");
            Step(steps, "1", L("Place your .ktr script under Assets.",
                "将 .ktr 剧本放入 Assets 目录。", ".ktr ファイルを Assets に追加します。"));
            Step(steps, "2", L("Import a UI template below. Locate its prefab and drag it into your scene.",
                "导入 UI 模板，点「定位资源」，把预制件拖入场景。",
                "下の UI テンプレートをインポートし、プレハブをシーンに配置します。"));
            Step(steps, "3", L("Assign the script to KtoryPlayer → Script, then press Play.",
                "将剧本拖到 KtoryPlayer 的 Script 字段，按 Play。",
                "KtoryPlayer の Script にファイルを設定し、再生します。"));

            var checks = Box(guide, "checks");
            Text(checks, L("UI template requirements", "UI 模板依赖", "UI テンプレートの依存関係"), "heading");
            const string uiPackage = "com.unity.ugui";
#if UNITY_2023_2_OR_NEWER
            const string tmpPackage = uiPackage;
#else
            const string tmpPackage = "com.unity.textmeshpro";
#endif
            if (!requirements.UI && !requirements.TMP && tmpPackage == uiPackage)
                Dependency(checks, "uGUI + TextMeshPro", false, uiPackage);
            else
            {
                Dependency(checks, "uGUI", requirements.UI, uiPackage);
                Dependency(checks, "TextMeshPro", requirements.TMP, tmpPackage);
            }
            if (!requirements.Audio) Dependency(checks, "Audio", false, WelcomeRequirements.AudioPackage);
            var row = CheckRow(checks, L("TMP Essentials", "TMP 基础资源", "TMP 基本リソース"), requirements.Essentials);
            if (requirements.Essentials) return;
            var import = ActionButton(row, L("Import", "导入", "インポート"), () =>
            {
                if (!EditorApplication.ExecuteMenuItem("Window/TextMeshPro/Import TMP Essential Resources"))
                    ShowNotification(new GUIContent("Window → TextMeshPro → Import TMP Essential Resources"));
            });
            import.name = "import-tmp";
            import.tooltip = "TMP Essential Resources";
            import.SetEnabled(CanInstall && requirements.UI && requirements.TMP);
        }

        private VisualElement CheckRow(VisualElement parent, string name, bool ready)
        {
            var row = Box(parent, "check");
            Box(row, "dot").EnableInClassList("ready", ready);
            Text(row, name, "grow");
            if (ready) Text(row, L("Ready", "已就绪", "準備完了"), "ready-text");
            return row;
        }

        private void Dependency(VisualElement parent, string label, bool ready, string id)
        {
            var row = CheckRow(parent, label, ready);
            if (ready) return;
            bool registered = PackageInfo.GetAllRegisteredPackages().Any(pkg => pkg.name == id);
            var action = ActionButton(row, registered ? L("Manage", "管理", "管理") : L("Install", "安装", "インストール"), () =>
            {
                if (registered) PackageWindow.Open(id);
                else if (CanInstall)
                {
                    installing = UnityEditor.PackageManager.Client.Add(id);
                    Refresh();
                }
            });
            action.name = id;
            action.tooltip = id;
            action.SetEnabled(CanInstall);
        }

        private void OnInspectorUpdate()
        {
            if (installing == null || !installing.IsCompleted) return;
            var error = installing.Error;
            installing = null;
            if (error != null) EditorUtility.DisplayDialog("Ktory for Unity", error.message, "OK");
            Refresh();
        }

        private static void Step(VisualElement parent, string n, string message)
        {
            var row = Box(parent, "step");
            Text(row, n, "number");
            Text(row, message, "detail");
        }

        private void SampleRow(VisualElement parent, WelcomeSample item, bool canImportUI)
        {
            var row = Box(parent, "sample");
            row.name = item.Folder;
            if (item.IsStage) row.AddToClassList("stage");
            var icon = item.IsStage ? "SceneAsset Icon" : item.IsProbe ? "cs Script Icon" : "Prefab Icon";
            Add(row, new Image { image = EditorGUIUtility.IconContent(icon).image }, "sample-icon");
            var description = Box(row, "grow");
            Text(description, item.Sample.displayName, "sample-name");
            var summary = item.IsStage
                ? L("A visual novel stage with portraits, backgrounds, music and 27 stage tags.",
                    "视觉小说舞台预制件，支持立绘、背景、音乐和 27 个舞台标签。",
                    "立ち絵、背景、音楽、27 個のステージタグに対応したプレハブ。")
                : item.IsProbe
                ? L("Connect your own player to the debugger with a C# example.",
                    "用 C# 示例了解如何将自己的播放器接入调试器。",
                    "独自のプレイヤーをデバッガーに接続する C# の実装例。")
                : item.Folder == "MinimalUI"
                ? L("An editable prefab for dialogue, choices and input.",
                    "可自由修改的对话框、选项和输入预制件。", "台詞、選択肢、入力をまとめた編集可能なプレハブ。")
                : item.Sample.description;
            Text(description, summary, "detail");

            bool installed = item.Existing != null;
            string label = installed
                ? L("Locate", "定位资源", "場所を表示")
                : L("Import", "导入", "インポート");
            var button = ActionButton(row, label, () => Use(item));
            button.name = installed ? "locate" : "import";
            button.tooltip = item.Existing ?? item.Sample.importPath;
            button.EnableInClassList("primary", item.IsStage && !installed);
            button.SetEnabled(installed || ((item.IsProbe || canImportUI) && CanInstall));
        }

        private void Use(WelcomeSample item)
        {
            try
            {
                if (item.Existing == null && CanInstall)
                {
                    if (item.Import()) { Refresh(); return; }
                }
                var path = item.SelectionPath();
                var asset = path == null ? null : AssetDatabase.LoadMainAssetAtPath(path);
                if (asset == null)
                    ShowNotification(new GUIContent(L("Check this sample in Package Manager.", "请在 Package Manager 中检查此示例。",
                        "Package Manager でサンプルを確認してください。")));
                else
                {
                    Selection.activeObject = asset;
                    EditorGUIUtility.PingObject(asset);
                }
                Refresh();
            }
            catch (Exception error) when (!(error is ExitGUIException))
            {
                EditorUtility.DisplayDialog("Ktory for Unity", error.Message, "OK");
            }
        }

        private async void CheckForUpdates()
        {
            if (checking != null) return;
            using var client = new HttpClient { Timeout = TimeSpan.FromSeconds(10) };
            checking = client;
            checkError = null;
            result = null;
            Refresh();
            try
            {
                client.DefaultRequestHeaders.UserAgent.ParseAdd("Ktory-Unity-Editor");
                var latest = await WelcomeUpdate.Check(client.GetStringAsync);
                if (checking == client) result = latest;
            }
            catch (Exception error)
            {
                if (checking == client) checkError = error.Message;
            }
            finally
            {
                if (checking == client)
                {
                    checking = null;
                    Refresh();
                }
            }
        }

        private void UpdateStatus(VisualElement parent, PackageInfo? package)
        {
            if (!string.IsNullOrEmpty(checkError))
            {
                var error = Text(parent, L("Could not reach the UPM branch. Check your connection and retry.",
                    "无法获取 UPM 分支信息，请检查网络后重试。", "UPM ブランチを確認できません。接続を確認して再試行してください。"), "notice");
                error.tooltip = checkError;
                return;
            }
            var latest = result;
            if (latest == null || package == null) return;
            var match = latest.Compare(package.git?.hash, package.version);
            var message = match switch
            {
                WelcomeUpdate.Match.SameCommit => L("Up to date", "已是最新提交", "最新のコミットです"),
                WelcomeUpdate.Match.DifferentCommit => L("Different commit", "与当前提交不同", "コミットが異なります"),
                WelcomeUpdate.Match.SameVersion => L("Same version number", "版本号相同", "バージョン番号は同じです"),
                _ => L("Different version", "版本号不同", "バージョン番号が異なります")
            };
            var row = Box(parent, "notice");
            Text(row, $"upm  ·  {latest.Version}  ·  {latest.Hash.Substring(0, 7)}   {message}", "detail");
            Link(row, L("Details", "查看详情", "詳細"), WelcomeUpdate.Repository + "/tree/" + latest.Hash);
            if (match == WelcomeUpdate.Match.SameCommit) return;
            var copy = ActionButton(row, L("Copy Git URL", "复制 Git 地址", "Git URL をコピー"), () =>
            {
                EditorGUIUtility.systemCopyBuffer = latest.GitUrl;
                ShowNotification(new GUIContent(L("Git URL copied", "已复制 Git 地址", "Git URL をコピーしました")), 1);
            });
            copy.tooltip = latest.GitUrl;
        }
    }
}
