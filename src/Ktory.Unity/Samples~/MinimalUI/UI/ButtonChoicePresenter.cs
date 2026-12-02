using System;
using System.Collections.Generic;
using Ktory.Core.Runtime;
using TMPro;
using UnityEngine;
using UnityEngine.UI;

namespace Ktory.Unity.MinimalUI
{
    public sealed class ButtonChoicePresenter : KtoryChoicePresenter
    {
        public RectTransform container;
        public Button buttonTemplate;
        public LanguageFonts fonts;
        private readonly List<Button> pool = new List<Button>();
        public override void Show(ChoicePayload choice, Action<string> submit)
        {
            Clear();
            for (int i = 0; i < choice.Options.Count; i++)
            {
                if (i == pool.Count) pool.Add(Instantiate(buttonTemplate, container));
                var button = pool[i];
                var option = choice.Options[i];
                var labels = button.GetComponentsInChildren<TMP_Text>(true);
                var primary = labels[0];
                var secondary = option.Text.Secondary;
                if (fonts != null) fonts.Apply(primary, LanguageFonts.LanguageOf(option.Text.Primary));
                primary.text = TmpText.Format(option.Text.Primary);
                if (labels.Length > 1)
                {
                    var translation = labels[1];
                    if (fonts != null) fonts.Apply(translation, LanguageFonts.LanguageOf(secondary));
                    translation.text = TmpText.Format(secondary);
                    translation.gameObject.SetActive(secondary != null);
                    var anchors = primary.rectTransform.anchorMin;
                    anchors.y = secondary != null ? translation.rectTransform.anchorMax.y : translation.rectTransform.anchorMin.y;
                    primary.rectTransform.anchorMin = anchors;
                }
                else if (secondary != null) primary.text += "\n" + TmpText.Format(secondary);
                button.interactable = option.CanSelect;
                string id = option.Id;
                button.onClick.AddListener(() => submit(id));
                button.gameObject.SetActive(true);
            }
        }
        public override void Clear()
        {
            if (buttonTemplate != null) buttonTemplate.gameObject.SetActive(false);
            foreach (var button in pool)
            {
                button.onClick.RemoveAllListeners();
                button.gameObject.SetActive(false);
            }
        }
    }
}
