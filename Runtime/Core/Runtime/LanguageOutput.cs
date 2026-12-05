using System;
using System.Collections.Generic;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    public partial class KtorySequencer
    {
        private readonly Dictionary<KtoryBlock, (string Primary, string? Secondary)> _sectionLanguageOutputs
            = new Dictionary<KtoryBlock, (string, string?)>();
        private string? _requestedLocale;

        /// <summary>Global secondary locale preference. Null leaves that preference unset.</summary>
        public string? SecondaryLanguage { get; private set; }

        /// <summary>Changes the primary locale while preserving the secondary configuration.</summary>
        public void SetLanguage(string? requestedLocale) => SetLanguageOutput(requestedLocale, SecondaryLanguage);

        /// <summary>
        /// Refreshes only localized values. Hosts must preserve printing and timing state when
        /// only this preference changes; secondary output never contributes to reading estimates.
        /// </summary>
        public void SetSecondaryLanguage(string? requestedLocale) => SetLanguageOutput(_requestedLocale, requestedLocale);

        /// <summary>Atomically updates language preferences without executing story instructions.</summary>
        public void SetLanguageOutput(string? primaryLocale, string? secondaryLocale)
        {
            EnsureNotExecuting();
            try
            {
                var secondary = NormalizeSecondaryLanguage(secondaryLocale);
                if (SameLocale(_requestedLocale, primaryLocale) && SameLocale(SecondaryLanguage, secondary)) return;

                _requestedLocale = primaryLocale;
                RequestedLanguage = primaryLocale ?? DefaultLanguage ?? "zh";
                SecondaryLanguage = secondary;
                RefreshAllLanguageOutputs();
            }
            catch (Exception error) { TraceError(error); throw; }
        }

        private static string? NormalizeSecondaryLanguage(string? locale) => string.IsNullOrWhiteSpace(locale) ? null : locale;

        /// <summary>Overrides both output locales for a section. A null secondary disables that position.</summary>
        public void SetSectionLanguageOutput(string section, string primaryLocale, string? secondaryLocale)
        {
            EnsureNotExecuting();
            var block = GetLanguageSection(section);
            if (string.IsNullOrWhiteSpace(primaryLocale))
                throw new ArgumentException("A primary locale is required.", nameof(primaryLocale));
            var secondary = NormalizeSecondaryLanguage(secondaryLocale);
            if (_sectionLanguageOutputs.TryGetValue(block, out var previous) &&
                SameLocale(previous.Primary, primaryLocale) && SameLocale(previous.Secondary, secondary)) return;

            _sectionLanguageOutputs[block] = (primaryLocale, secondary);
            RefreshAllLanguageOutputs();
        }

        /// <summary>Restores the section's script settings and the global output preferences.</summary>
        public void ClearSectionLanguageOutput(string section)
        {
            EnsureNotExecuting();
            if (_sectionLanguageOutputs.Remove(GetLanguageSection(section))) RefreshAllLanguageOutputs();
        }

        private KtoryBlock GetLanguageSection(string section)
        {
            if (File.TryGetBlock(section, out var block)) return block;
            throw new ArgumentException($"Section '{section}' was not found.", nameof(section));
        }

        private static bool SameLocale(string? first, string? second)
            => string.Equals(first, second, StringComparison.OrdinalIgnoreCase);

        private (string Primary, string? Secondary, string? Baseline) GetLanguageOutput(KtoryBlock? section)
        {
            var settings = section?.Languages;
            var baseline = settings?.DefaultLanguage ?? DefaultLanguage;
            if (section != null && _sectionLanguageOutputs.TryGetValue(section, out var pair))
                return (pair.Primary, pair.Secondary, baseline);

            var fixedPrimary = settings?.PrimaryLanguage;
            var primary = fixedPrimary ?? _requestedLocale ?? baseline ?? RequestedLanguage;
            var fixedSecondary = settings?.SecondaryLanguage;
            if (fixedSecondary != null)
                return (primary, SameLocale(fixedSecondary, "off") ? null : fixedSecondary, baseline);

            var secondary = SecondaryLanguage;
            if (fixedPrimary != null)
            {
                secondary = !string.IsNullOrWhiteSpace(_requestedLocale) && !SameLocale(_requestedLocale, primary)
                    ? _requestedLocale
                    : SameLocale(secondary, primary) ? null : secondary;
            }
            return (primary, secondary, baseline);
        }

        private LanguageRefreshChange RefreshCurrentChoiceLanguage(ContainerStep container, ChoicePayload choice)
        {
            var change = LanguageRefreshChange.Unchanged;
            // Preserve option identities and selectability without re-evaluating host conditions.
            for (int i = 0; i < container.Items.Count; i++)
            {
                var option = choice.Options[i];
                var previous = option.Text;
                RefreshChoiceOptionLanguage(container.Items[i], option);
                var optionChange = LocalizedTextOutput.GetChange(previous, option.Text);
                if (optionChange > change) change = optionChange;
            }
            return change;
        }
    }
}
