using System;
using System.Collections.Generic;
using Ktory.Core.Ast;
using Ktory.Core.Runtime;
using TMPro;
using UnityEngine;
using UnityEngine.UI;

namespace Ktory.Unity.MinimalUI
{
    // The sample uses the tag handler lifecycle for ticking and synchronous session reset.
    public sealed class StoryEndPanel : KtoryTagHandler
    {
        private const float FadeInDuration = 0.3f;

        public KtoryPlayer player;
        public PortraitTagHandler portraits;
        public BgmTagHandler bgm;
        public CanvasGroup panel;
        public TMP_Text title;
        public Button restartButton;
        public TMP_Text restartLabel;
        public LanguageFonts fonts;

        private readonly List<TmpLinePresenter> exitingDisplays = new List<TmpLinePresenter>();
        private bool waitingForDisplays;
        private bool completed;
        private float elapsed;
        private string displayedLanguage;

        public override IEnumerable<string> TagNames => Array.Empty<string>();
        public override void Handle(TagData tag, KtoryTagContext ctx) { }

        private void OnEnable()
        {
            Clear();
            if (player != null) player.Completed += OnCompleted;
            if (restartButton != null) restartButton.onClick.AddListener(Restart);
        }

        private void OnDisable()
        {
            if (player != null) player.Completed -= OnCompleted;
            if (restartButton != null) restartButton.onClick.RemoveListener(Restart);
            Clear();
        }

        public override void Clear()
        {
            waitingForDisplays = false;
            exitingDisplays.Clear();
            completed = false;
            elapsed = 0;
            displayedLanguage = null;
            if (panel == null) return;
            panel.alpha = 0;
            panel.interactable = false;
            panel.gameObject.SetActive(false);
        }

        private void OnCompleted()
        {
            var session = player.CurrentSequencer;
            if (session?.Status != ExecutionStatus.Completed) return;

            waitingForDisplays = player.HasPendingDisplayLifetime;
            if (!waitingForDisplays) BeginCompletion(session);
        }

        private IEnumerable<KtoryLinePresenter> LinePresenters()
        {
            yield return player.mainLinePresenter;
            foreach (var route in player.trackPresenters)
                yield return route.presenter;
        }

        private void BeginCompletion(KtorySequencer session)
        {
            foreach (var presenter in LinePresenters())
            {
                if (waitingForDisplays && presenter is TmpLinePresenter line && line.IsFadingOut)
                    exitingDisplays.Add(line);
                else
                    presenter?.Clear();
            }
            player.choicePresenter?.Clear();

            // These displays are leaving, so later language changes must not repopulate them.
            foreach (var output in session.GetRetainedPresentations())
                session.ReleaseOutput(output.Token);

            portraits.FadeOut();
            bgm.StopBgm(1.5);
            waitingForDisplays = false;
            completed = true;
        }

        public override void Tick(float dt)
        {
            if (waitingForDisplays)
            {
                var session = player.CurrentSequencer;
                if (session?.Status == ExecutionStatus.Completed && !player.HasPendingDisplayLifetime)
                    BeginCompletion(session);
                return;
            }
            if (!completed) return;
            elapsed += dt;
            if (exitingDisplays.Count > 0)
            {
                // Keep the lyric's own exit intact before starting the panel fade.
                elapsed = Mathf.Min(elapsed, PortraitTagHandler.ExitDuration);
                foreach (var line in exitingDisplays)
                    if (line.IsFadingOut) return;
                foreach (var line in exitingDisplays)
                    line.Clear();
                exitingDisplays.Clear();
            }
            if (elapsed < PortraitTagHandler.ExitDuration) return;

            var language = string.IsNullOrWhiteSpace(player.primaryLanguage)
                ? player.CurrentSequencer?.RequestedLanguage ?? "en"
                : player.primaryLanguage;
            if (displayedLanguage != language) UpdateLabels(language);
            panel.alpha = Mathf.Clamp01((elapsed - PortraitTagHandler.ExitDuration) / FadeInDuration);
            panel.interactable = panel.alpha >= 1;
            if (!panel.gameObject.activeSelf) panel.gameObject.SetActive(true);
        }

        private void UpdateLabels(string language)
        {
            displayedLanguage = language;
            if (language.StartsWith("zh", StringComparison.OrdinalIgnoreCase))
                (title.text, restartLabel.text) = ("演出结束", "重新开始");
            else if (language.StartsWith("ja", StringComparison.OrdinalIgnoreCase))
                (title.text, restartLabel.text) = ("終演", "最初から");
            else
                (title.text, restartLabel.text) = ("The End", "Restart");

            if (fonts == null) return;
            fonts.Apply(title, language);
            fonts.Apply(restartLabel, language);
        }

        private void Restart()
        {
            if (completed && panel.interactable) player.Play();
        }
    }
}
