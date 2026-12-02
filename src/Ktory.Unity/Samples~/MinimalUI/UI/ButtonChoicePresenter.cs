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
        private readonly List<Button> pool = new List<Button>();
        public override void Show(ChoicePayload choice, Action<string> submit)
        {
            Clear();
            for (int i = 0; i < choice.Options.Count; i++)
            {
                if (i == pool.Count) pool.Add(Instantiate(buttonTemplate, container));
                var button = pool[i];
                var option = choice.Options[i];
                var text = button.GetComponentInChildren<TMP_Text>(true);
                text.text = TmpText.Format(option.Text.Primary);
                if (option.Text.Secondary != null) text.text += "\n" + TmpText.Format(option.Text.Secondary);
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
