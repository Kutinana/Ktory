using System;
using System.Collections.Generic;
using Ktory.Core.Ast;

namespace Ktory.Core.Runtime
{
    public partial class KtorySequencer
    {
        // Refreshing the same presentation may discover a new missing locale, but does not
        // repeat a warning already reported for that presentation and locale combination.
        private HashSet<string> _reportedFallbackWarnings => _lane.FallbackWarnings;

        private void WarnFallbackOnce(string message, int line)
        {
            if (_reportedFallbackWarnings.Add(line + ":" + message))
                Trace(ExecutionTraceKind.Warning, message, line);
        }

        private void WarnMissingTranslations(string subject, int line, string actualLocale,
            (string Primary, string? Secondary, string? Baseline) languages)
        {
            WarnFallbackOnce(
                $"{subject} has no translation for requested language '{languages.Primary}' or default language '{languages.Baseline}'; using available language '{actualLocale}'.",
                line);
        }

        private LanguageRefreshChange RefreshTextPayload(TextStep step, TextPayload payload, bool reportFallback = true)
        {
            var previousText = payload.Text;
            var previousSpeaker = payload.SpeakerName;
            var languages = GetLanguageOutput(step.Section);
            payload.Text = ResolveOutput(step.TextVariants, languages, out var textFallback, step.TextVariantSegments);
            if (textFallback && reportFallback) WarnMissingTranslations("Text", step.LineNumber, payload.ActualLanguage!, languages);

            if (!string.IsNullOrEmpty(step.Speaker) && File.SpeakersByAlias.TryGetValue(step.Speaker, out var speaker))
            {
                payload.SpeakerName = ResolveOutput(speaker.DisplayNames, languages, out var nameFallback,
                    inheritedLocale: SameLocale(languages.Baseline, DefaultLanguage) ? null : DefaultLanguage);
                if (string.IsNullOrEmpty(payload.SpeakerName.Primary.Content))
                {
                    payload.SpeakerName.Primary.Content = speaker.Id ?? string.Empty;
                    payload.SpeakerName.Primary.ActualLanguage = null;
                }
                payload.SpeakerId = speaker.Id ?? step.Speaker;
                if (nameFallback && reportFallback)
                    WarnMissingTranslations($"Speaker '{step.Speaker}' (declared at line {speaker.LineNumber})",
                        step.LineNumber, payload.SpeakerName.Primary.ActualLanguage!, languages);
            }
            else
            {
                payload.SpeakerId = step.Speaker;
                payload.SpeakerName = string.IsNullOrEmpty(step.Speaker) ? null : new LocalizedTextOutput
                {
                    Primary = new ResolvedLocalizedValue { Content = step.Speaker!, RequestedLanguage = languages.Primary }
                };
            }
            var textChange = LocalizedTextOutput.GetChange(previousText, payload.Text);
            var speakerChange = LocalizedTextOutput.GetChange(previousSpeaker, payload.SpeakerName);
            return textChange > speakerChange ? textChange : speakerChange;
        }

        private void RefreshChoiceOptionLanguage(ContainerItem item, ChoiceOption option, bool reportFallback = true)
        {
            var languages = GetLanguageOutput(item.Section);
            option.Text = ResolveOutput(item.LabelVariants, languages, out var fallback, item.LabelVariantSegments);
            if (fallback && reportFallback) WarnMissingTranslations("Choice label", item.LineNumber, option.ActualLanguage!, languages);
        }

        private static LocalizedTextOutput ResolveOutput(Dictionary<string, string> variants,
            (string Primary, string? Secondary, string? Baseline) languages, out bool usedAvailableFallback,
            Dictionary<string, IReadOnlyList<TextSegment>>? segments = null, string? inheritedLocale = null)
        {
            var content = LocalizedValueSelector.Select(variants, languages.Primary, languages.Baseline,
                out var actualLocale, out usedAvailableFallback, out _, out var key, inheritedLocale);
            return new LocalizedTextOutput
            {
                Primary = new ResolvedLocalizedValue
                {
                    Content = content,
                    RequestedLanguage = languages.Primary,
                    ActualLanguage = actualLocale,
                    Segments = key != null && segments != null && segments.TryGetValue(key, out var pieces) ? pieces : null
                },
                Secondary = ResolveSecondary(variants, languages.Secondary, languages.Baseline, actualLocale, segments)
            };
        }

        private static ResolvedLocalizedValue? ResolveSecondary(Dictionary<string, string> variants,
            string? requested, string? baseline, string? primaryActualLocale,
            Dictionary<string, IReadOnlyList<TextSegment>>? segments)
        {
            if (requested == null || SameLocale(requested, primaryActualLocale))
                return null;

            // Secondary output is an additional translation, never a fallback copy. A bare
            // value belongs to the section's baseline only when one is defined.
            string key = requested;
            if (!variants.TryGetValue(key, out var content) || string.IsNullOrEmpty(content))
            {
                key = string.Empty;
                if (!(SameLocale(requested, baseline) &&
                      variants.TryGetValue(key, out content) && !string.IsNullOrEmpty(content))) return null;
            }

            return new ResolvedLocalizedValue
            {
                Content = content,
                RequestedLanguage = requested,
                ActualLanguage = requested,
                Segments = segments != null && segments.TryGetValue(key, out var pieces) ? pieces : null
            };
        }

        private bool EvaluateGuard(string expression, int line)
        {
            if (Evaluator is DefaultExpressionEvaluator standard)
            {
                if (standard.TryEvaluateCondition(expression, out var result)) return result;
                if (standard.IgnoreUnknownConditions) return true;
                WarnFallbackOnce($"Unknown condition '{expression}' is treated as false by the game evaluator. Provide a host evaluator or define the condition.", line);
                return false;
            }

            // A custom evaluator owns the meaning of its bool result; false is not a diagnosis.
            return Evaluator.EvaluateCondition(expression);
        }
    }
}
