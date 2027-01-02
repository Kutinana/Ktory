using System;
using System.Collections.Generic;
using System.Linq;
using Ktory.Core.Ast;
using TMPro;
using UnityEngine;
using UnityEngine.UI;

namespace Ktory.Unity.Stage
{
    [RequireComponent(typeof(KtoryPlayer))]
    [DisallowMultipleComponent]
    public sealed class StageStandard : KtoryTagHandler
    {
        [Tooltip("Path below Resources, or the root passed to the optional provider.")]
        public string assetRoot = "KtoryStageDemo";
        public StageAssets provider;
        public TMP_FontAsset font;
        public bool reduceMotion;
        [Min(1)] public float charactersPerSecond = 48;
        public KtoryPlayer Player { get; private set; }
        public StageState State { get; private set; }
        /// <summary>Optional project presets. Set the duration and sampler on the supplied animation.</summary>
        public Action<StageAnimation, ParameterizedValue> ConfigureAnimation { get; set; }
        internal float Height => 720;
        internal float Aspect => 16f / 9;
        private StageAudio audioBus;
        private StageView view;
        private TMP_FontAsset demoFont;
        private GameObject replay;

        private static readonly string[] Names = {
            "bg", "bgClear", "bgPan", "cg", "cgClear", "tint", "portrait", "portraitClear", "portraitEnter", "portraitExit",
            "expression", "portraitMotion", "cameraZoom", "shake", "flash", "fadeOut", "fadeIn",
            "playBgm", "pauseBgm", "setBgmVolume", "stopBgm", "playAmbience", "stopAmbience",
            "playSe", "voice", "hideUi", "showUi"
        };
        public override IEnumerable<string> TagNames => Names;
        // Claim these tags, but only render the ordered, validated frame for this beat.
        public override void Handle(TagData tag, KtoryTagContext context) { }

        private void Awake()
        {
            Player = GetComponent<KtoryPlayer>();
            Player.ReduceStageMotion = reduceMotion;
            if (font == null && assetRoot == "KtoryStageDemo")
            {
                var source = Resources.Load<Font>("KtoryStageDemo/KtoryDemoSerif");
                if (source != null) demoFont = TMP_FontAsset.CreateFontAsset(source);
            }
            var assets = new StageResolver(this);
            var canvas = new GameObject("Stage Canvas", typeof(RectTransform), typeof(Canvas), typeof(CanvasScaler), typeof(GraphicRaycaster));
            canvas.transform.SetParent(transform, false);
            canvas.GetComponent<Canvas>().renderMode = RenderMode.ScreenSpaceOverlay;
            var scaler = canvas.GetComponent<CanvasScaler>();
            scaler.uiScaleMode = CanvasScaler.ScaleMode.ScaleWithScreenSize;
            scaler.referenceResolution = new Vector2(1280, Height);
            scaler.screenMatchMode = CanvasScaler.ScreenMatchMode.Expand;
            Surface(canvas.transform, "Letterbox", Color.black);
            var root = Fill(canvas.transform, "Stage");
            root.anchorMin = root.anchorMax = Vector2.one * .5f;
            root.sizeDelta = scaler.referenceResolution;
            root.gameObject.AddComponent<RectMask2D>();
            var ui = Fill(root, "Interface").gameObject.AddComponent<CanvasGroup>();
            view = new StageView(this, assets, root, ui);
            audioBus = new StageAudio(transform, assets);
            var clock = gameObject.AddComponent<StageClock>();
            clock.Audio = audioBus;
            Player.clockSources = Player.clockSources.Where(c => c != null && c.SourceName != clock.SourceName).Append(clock).ToArray();
            Player.tagHandlers = Player.tagHandlers.Where(t => t != this).Append(this).ToArray();
            Player.StageFrame += Apply;
            Player.StageSkip += view.Finish;
            Player.Completed += End;
            BuildUI(root, ui);
        }

        private void OnDestroy()
        {
            if (demoFont != null)
            {
                foreach (var atlas in demoFont.atlasTextures) if (atlas != null) Destroy(atlas);
                Destroy(demoFont.material);
                Destroy(demoFont);
            }
            if (Player == null || view == null) return;
            Player.StageFrame -= Apply;
            Player.StageSkip -= view.Finish;
            Player.Completed -= End;
        }

        private void Apply(string json)
        {
            var frame = JsonUtility.FromJson<StageFrame>(json);
            HashSet<string> handled = null;
            if (ConfigureAnimation != null && frame.animations != null && frame.warnings.Any(w => !string.IsNullOrEmpty(w.customAnimation)))
            {
                var presets = KtoryPlayer.ReadCustomAnimations(json);
                foreach (var animation in frame.animations)
                {
                    if (!presets.TryGetValue(animation.target, out var preset)) continue;
                    ConfigureAnimation(animation, preset);
                    if (animation.SampleCustom != null) (handled ??= new HashSet<string>()).Add(preset.Name);
                }
            }
            foreach (var warning in frame.warnings)
                if (handled == null || !handled.Contains(warning.customAnimation))
                    Debug.LogWarning($"Stage line {warning.line}: {warning.message}", this);
            State = frame.state;
            view.Apply(frame);
            audioBus.Apply(frame, false);
        }

        public override void Tick(float dt)
        {
            view.Tick(dt);
            audioBus.Tick(dt);
            if (endPending && !Player.HasPendingDisplayLifetime) End();
        }

        private bool endPending;
        private void End()
        {
            endPending = Player.HasPendingDisplayLifetime;
            if (endPending) return;
            Clear();
            replay.SetActive(true);
        }

        public override void Clear()
        {
            if (Player != null) Player.ReduceStageMotion = reduceMotion;
            endPending = false;
            if (replay != null) replay.SetActive(false);
            view?.Clear();
            audioBus?.Clear();
            State = null;
        }

        [Serializable]
        public sealed class Checkpoint
        {
            public string story, state;
            public float music, ambience, pan;
        }

        public Checkpoint SaveStage() => new Checkpoint
        {
            story = Player.SaveSnapshot(), state = Player.SaveStageState(),
            music = (float)(audioBus.Position ?? 0), ambience = audioBus.AmbiencePosition, pan = view.Pan
        };

        public bool RestoreStage(Checkpoint save)
        {
            var changed = Player.LoadSnapshot(save.story, save.state);
            var state = JsonUtility.FromJson<StageState>(Player.SaveStageState());
            Clear();
            State = state;
            var frame = new StageFrame { kind = "restore", state = state, changed = Array.Empty<string>(),
                shots = Array.Empty<StageCue>(), exitSeconds = new float[3] };
            view.Apply(frame, true, save.pan);
            audioBus.Apply(frame, true);
            audioBus.Seek(save.music, save.ambience);
            return changed;
        }

        internal static RectTransform Fill(Transform parent, string label)
        {
            var rect = (RectTransform)new GameObject(label, typeof(RectTransform)).transform;
            rect.SetParent(parent, false);
            Area(rect, 0, 0, 1, 1);
            return rect;
        }

        private static void Area(RectTransform rect, float x, float y, float right, float top)
        {
            rect.anchorMin = new Vector2(x, y);
            rect.anchorMax = new Vector2(right, top);
            rect.offsetMin = rect.offsetMax = Vector2.zero;
        }

        internal static Image Surface(Transform parent, string name, Color color)
        {
            var image = Fill(parent, name).gameObject.AddComponent<Image>();
            image.color = color;
            image.raycastTarget = false;
            return image;
        }

        internal TMP_Text Label(Transform parent, string name, float size, string text = "")
        {
            var label = Fill(parent, name).gameObject.AddComponent<TextMeshProUGUI>();
            if (font != null || demoFont != null) label.font = font != null ? font : demoFont;
            label.fontSize = size;
            label.raycastTarget = false;
            label.alignment = TextAlignmentOptions.MidlineLeft;
            label.text = text;
            return label;
        }

        private Button ButtonOn(Transform parent, string name, Color color)
        {
            var image = Surface(parent, name, color);
            image.raycastTarget = true;
            var button = image.gameObject.AddComponent<Button>();
            button.targetGraphic = image;
            return button;
        }

        private void BuildUI(RectTransform root, CanvasGroup ui)
        {
            var advance = ButtonOn(root, "Advance", Color.clear);
            advance.navigation = new Navigation { mode = Navigation.Mode.None };
            advance.transform.SetSiblingIndex(ui.transform.GetSiblingIndex());
            advance.onClick.AddListener(Player.Advance);
            var panel = Surface(ui.transform, "Dialogue", new Color32(11, 18, 35, 227));
            Area(panel.rectTransform, .065f, .055f, .935f, .328f);
            var fonts = GetComponent<LanguageFonts>();
            var line = panel.gameObject.AddComponent<TmpLinePresenter>();
            line.fonts = fonts;
            line.group = panel.gameObject.AddComponent<CanvasGroup>();
            line.charsPerSecond = charactersPerSecond;
            line.speaker = Label(panel.transform, "Speaker", 24);
            line.speaker.color = new Color32(255, 209, 138, 255);
            Area(line.speaker.rectTransform, .04f, .73f, .96f, .94f);
            line.body = Label(panel.transform, "Text", 28);
            Area(line.body.rectTransform, .04f, .32f, .96f, .75f);
            line.secondary = Label(panel.transform, "Translation", 21);
            line.secondary.color = new Color32(190, 204, 226, 255);
            Area(line.secondary.rectTransform, .04f, .035f, .96f, .33f);
            Player.mainLinePresenter = line;
            var lyrics = Fill(ui.transform, "Auxiliary").gameObject.AddComponent<TmpLinePresenter>();
            lyrics.group = lyrics.gameObject.AddComponent<CanvasGroup>();
            lyrics.fonts = fonts;
            lyrics.method = TmpLinePresenter.Method.Instant;
            lyrics.body = Label(lyrics.transform, "Text", 26);
            lyrics.secondary = Label(lyrics.transform, "Translation", 20);
            lyrics.body.alignment = lyrics.secondary.alignment = TextAlignmentOptions.Center;
            Area(lyrics.body.rectTransform, .1f, .85f, .9f, .96f);
            Area(lyrics.secondary.rectTransform, .1f, .77f, .9f, .85f);
            Player.trackPresenters.Add(new KtoryPlayer.TrackPresenter { presenter = lyrics });
            var choice = gameObject.AddComponent<ButtonChoicePresenter>();
            choice.fonts = fonts;
            choice.container = Fill(ui.transform, "Choices");
            Area(choice.container, .24f, .07f, .76f, .93f);
            var layout = choice.container.gameObject.AddComponent<VerticalLayoutGroup>();
            layout.childAlignment = TextAnchor.LowerCenter;
            layout.childControlHeight = layout.childControlWidth = true;
            layout.childForceExpandHeight = false;
            layout.spacing = 12;
            var color = new Color32(47, 74, 101, 245);
            var option = ButtonOn(choice.container, "Option", color);
            option.gameObject.AddComponent<LayoutElement>().preferredHeight = 82;
            var primary = Label(option.transform, "Label", 24);
            var secondary = Label(option.transform, "Translation", 18);
            primary.alignment = secondary.alignment = TextAlignmentOptions.Center;
            Area(primary.rectTransform, .03f, .42f, .97f, .98f);
            Area(secondary.rectTransform, .03f, .02f, .97f, .42f);
            choice.buttonTemplate = option;
            Player.choicePresenter = choice;
            var ending = Surface(root, "End", new Color32(10, 15, 26, 255));
            ending.raycastTarget = true;
            var restart = ButtonOn(ending.transform, "Replay", color);
            Area((RectTransform)restart.transform, .39f, .42f, .61f, .56f);
            Label(restart.transform, "Title", 26, "Replay").alignment = TextAlignmentOptions.Center;
            restart.onClick.AddListener(Player.Play);
            replay = ending.gameObject;
            replay.SetActive(false);
        }
    }
}
