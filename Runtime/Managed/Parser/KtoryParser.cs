using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;
using System.Text.RegularExpressions;
using Ktory.Core.Ast;
using Ktory.Core.Common;
using Ktory.Core.Desugar;
using Ktory.Core.Runtime;

namespace Ktory.Core.Parser
{
    public class KtoryParser
    {
        private class SourceLine
        {
            public int LineNumber { get; set; }
            public int Indent { get; set; }
            public string Text { get; set; } = string.Empty;
            public int TrimmedPrefixLength { get; set; }
            public List<(int Offset, int Line, int Column)>? RawSpanEnds { get; set; }

            public List<TagData> ParseTags() => ParseSuffixTags(Text);

            public List<TagData> ParseSuffixTags(string suffix)
            {
                var tags = TagParser.ParseTags(suffix);
                LocateSuffixTags(tags, suffix);
                return tags;
            }

            // The tag parsers report ranges relative to their input, always a suffix of Text.
            public void LocateSuffixTags(List<TagData> tags, string suffix)
            {
                int offset = TrimmedPrefixLength + Text.Length - suffix.Length;
                foreach (var tag in tags)
                {
                    var start = Locate(offset + tag.SourceRange.Column - 1);
                    var last = Locate(offset + tag.SourceRange.EndColumn - 2);
                    tag.SourceRange = (start.Line, start.Column, last.Line, last.Column + 1);
                }
            }

            private (int Line, int Column) Locate(int offset)
            {
                if (RawSpanEnds != null)
                {
                    for (int i = RawSpanEnds.Count - 1; i >= 0; i--)
                    {
                        var end = RawSpanEnds[i];
                        if (offset >= end.Offset) return (end.Line, end.Column + offset - end.Offset);
                    }
                }
                return (LineNumber, offset + 1);
            }
        }

        private static readonly Regex LanguageDeclarationRegex = new Regex(@"^@?(defaultLang|primaryLang|secondaryLang)\s*[:=]\s*(.*)$",
            RegexOptions.IgnoreCase | RegexOptions.CultureInvariant | RegexOptions.Compiled);
        private static readonly Regex LocaleCodeRegex = new Regex(@"^[a-zA-Z0-9_\-]+$", RegexOptions.Compiled);
        private static readonly Regex TagCheckRegex = new Regex(@"^@tagCheck\s*:\s*(.*)$", RegexOptions.IgnoreCase | RegexOptions.Compiled);
        private static readonly Regex LocaleVariantRegex = new Regex(@"^@([a-zA-Z0-9_\-]+)\s*[:：]\s*(.*)$", RegexOptions.Compiled);
        private static readonly Regex ItemRegex = new Regex(@"^([\*\+])\s*(.*)$", RegexOptions.Compiled);
        private static readonly Regex GuardConditionRegex = new Regex(@"^\?\s*\{([^\{\}]+)\}\s*(.*)$", RegexOptions.Compiled);
        private static readonly Regex SpeakerDeclarationRegex = new Regex(@"^@speaker(?:\s+([a-zA-Z0-9_\-]+))?\s*[:：]\s*(.*)$", RegexOptions.Compiled);
        private static readonly Regex OptionVariantRegex = new Regex(@"^@([a-zA-Z0-9_\-]+)\s*[:：]\s*(.*)$", RegexOptions.Compiled);
        private static readonly Regex ParallelHeaderRegex = new Regex(@"^#\s*(parallel|lane)(?=$|[^a-zA-Z0-9_\-])", RegexOptions.IgnoreCase | RegexOptions.Compiled);
        private RawTextProcessor _rawText = null!;

        public static KtoryFile Parse(string source)
        {
            var parser = new KtoryParser();
            var file = parser.ParseInternal(source);
            
            file.SourceFingerprint = SourceHash.Fingerprint(source.Replace("\r\n", "\n").Replace('\r', '\n'));
            file.BindSectionLanguages();
            file.BindSpeakerDefaults();
            KtoryValidator.Validate(file);
            file.BindLexicalAutoScopes();
            return file;
        }

        private KtoryFile ParseInternal(string source)
        {
            var file = new KtoryFile();
            _rawText = new RawTextProcessor(source);
            var lines = PreprocessLines(source);

            int index = 0;
            while (index < lines.Count)
            {
                var line = lines[index];
                if (!TryParseLanguageDeclaration(line, file.RootBlock.DeclaredLanguages))
                {
                    var match = TagCheckRegex.Match(line.Text);
                    if (!match.Success) break;
                    if (!string.Equals(match.Groups[1].Value, "off", StringComparison.OrdinalIgnoreCase))
                        throw new KtoryException("@tagCheck only supports 'off'.", line.LineNumber, line.Indent + 1);
                    file.TagCheckDisabled = true;
                }
                index++;
            }

            // Parse blocks: Root section + named sections
            KtoryBlock currentBlock = file.RootBlock;
            int sectionIndent = -1;

            while (index < lines.Count)
            {
                var line = lines[index];

                // A named section only owns lines deeper than its declaration.
                // This also leaves an empty section when the next line is root content.
                if (currentBlock != file.RootBlock && line.Indent <= sectionIndent)
                {
                    // Return to root section
                    currentBlock = file.RootBlock;
                    sectionIndent = -1;
                }

                // Check @speaker declaration
                if (line.Text.StartsWith("@speaker"))
                {
                    ParseSpeakerDeclaration(lines, ref index, file);
                    continue;
                }

                // Check if line is a Section Header === Label ===
                var label = ParseSectionHeader(line.Text);
                if (label != null)
                {
                    var newBlock = new KtoryBlock(label, isRoot: false)
                    {
                        StartLineNumber = line.LineNumber
                    };
                    file.AddBlock(newBlock);
                    currentBlock = newBlock;

                    sectionIndent = line.Indent;

                    index++;
                    while (index < lines.Count && lines[index].Indent > sectionIndent &&
                           TryParseLanguageDeclaration(lines[index], newBlock.DeclaredLanguages))
                        index++;
                    continue;
                }

                // Parse step node within currentBlock
                var step = ParseStep(lines, ref index, file, currentBlock);
                if (step != null)
                {
                    currentBlock.Steps.Add(step);
                }
            }

            var declaredDefault = file.RootBlock.DeclaredLanguages.DefaultLanguage;
            file.HasExplicitDefaultLang = declaredDefault != null;
            file.DefaultLang = declaredDefault ?? (file.HasLocalization ? "zh" : null);

            return file;
        }

        private static string? ParseSectionHeader(string text)
        {
            const string marker = "===";
            if (text.Length <= 2 * marker.Length ||
                !text.StartsWith(marker, StringComparison.Ordinal) ||
                !text.EndsWith(marker, StringComparison.Ordinal))
                return null;
            var name = text.Substring(marker.Length, text.Length - 2 * marker.Length).Trim();
            return IsSectionName(name) ? name : null;
        }

        private static bool IsSectionName(string name)
        {
            if (name.Length == 0) return false;
            for (int i = 0; i < name.Length; i++)
            {
                if (name[i] == '_' || name[i] == '-') continue;
                // Read a Unicode scalar so supplementary characters are accepted too.
                switch (CharUnicodeInfo.GetUnicodeCategory(name, i))
                {
                    case UnicodeCategory.UppercaseLetter:
                    case UnicodeCategory.LowercaseLetter:
                    case UnicodeCategory.TitlecaseLetter:
                    case UnicodeCategory.ModifierLetter:
                    case UnicodeCategory.OtherLetter:
                    case UnicodeCategory.NonSpacingMark:
                    case UnicodeCategory.SpacingCombiningMark:
                    case UnicodeCategory.EnclosingMark:
                    case UnicodeCategory.DecimalDigitNumber:
                    case UnicodeCategory.LetterNumber:
                    case UnicodeCategory.OtherNumber:
                        if (char.IsSurrogatePair(name, i)) i++;
                        break;
                    default:
                        return false;
                }
            }
            return true;
        }

        private static bool TryParseLanguageDeclaration(SourceLine line, SectionLanguages settings)
        {
            var match = LanguageDeclarationRegex.Match(line.Text);
            if (!match.Success) return false;
            var name = match.Groups[1].Value;
            var value = match.Groups[2].Value;
            if (!LocaleCodeRegex.IsMatch(value))
                throw new KtoryException($"@{name} requires a locale code.", line.LineNumber, line.TrimmedPrefixLength + 1);
            if (string.Equals(value, "off", StringComparison.OrdinalIgnoreCase) &&
                !string.Equals(name, "secondaryLang", StringComparison.OrdinalIgnoreCase))
                throw new KtoryException($"@{name} requires a locale code; only @secondaryLang accepts 'off'.",
                    line.LineNumber, line.TrimmedPrefixLength + 1);
            switch (name.ToLowerInvariant())
            {
                case "defaultlang": settings.DefaultLanguage = value; break;
                case "primarylang": settings.PrimaryLanguage = value; break;
                case "secondarylang": settings.SecondaryLanguage = value; break;
            }
            return true;
        }

        private static void RejectLanguageDeclaration(SourceLine line, string text)
        {
            var match = LanguageDeclarationRegex.Match(text);
            if (match.Success)
                throw new KtoryException($"@{match.Groups[1].Value} may only appear at the start of the file or at the start of a section.",
                    line.LineNumber, line.TrimmedPrefixLength + line.Text.IndexOf(text, StringComparison.Ordinal) + 1);
        }

        private StepNode? ParseStep(List<SourceLine> lines, ref int index, KtoryFile file, KtoryBlock currentBlock)
        {
            if (index >= lines.Count) return null;
            var line = lines[index];

            // Parallel and lane are structural headers, never ordinary directive beats.
            var structuralText = line.Text;
            var structuralGuard = GuardConditionRegex.Match(structuralText);
            if (structuralGuard.Success) structuralText = structuralGuard.Groups[2].Value.Trim();
            RejectLanguageDeclaration(line, structuralText);
            var structuralHeader = ParallelHeaderRegex.Match(structuralText);
            if (structuralHeader.Success)
            {
                throw new KtoryException("Legacy #parallel/#lane syntax is no longer supported. Migrate to #.track(source=..., name=...) and explicit #.awaitTrack(name=...) where completion is required.", line.LineNumber, line.Indent + 1);
            }

            // 0. Check @speaker declaration
            if (line.Text.StartsWith("@speaker"))
            {
                ParseSpeakerDeclaration(lines, ref index, file);
                return null;
            }

            // 1. Check Decorator line standalone (.name(...))
            if (line.Text.StartsWith("."))
            {
                if (currentBlock.Steps.Count == 0)
                {
                    throw new KtoryException(
                        "Decorator has no preceding anchor in this block.",
                        line.LineNumber, line.Indent + 1);
                }

                // Attach to previous step in current block
                var tags = line.ParseTags();
                var prev = currentBlock.Steps[currentBlock.Steps.Count - 1];
                prev.Tags.AddRange(tags);
                index++;
                return null;
            }

            // 2. Check Control Flow (-> Label, => Label, -> return, -> break, -> end)
            if (line.Text.StartsWith("->") || line.Text.StartsWith("=>"))
            {
                var cf = ParseControlFlow(line);
                index++;
                // Attach any trailing or next-line tags
                AttachFollowingTags(lines, ref index, cf, line.Indent);
                return cf;
            }

            // 3. Check Directive / Container (#)
            if (structuralText.StartsWith("#"))
            {
                return ParseDirectiveOrContainer(lines, ref index, file);
            }

            // 4. Text dialogue or narration (including ? {expr} guard)
            return ParseTextStep(lines, ref index, file);
        }

        private static string Unquote(string str)
        {
            var trimmed = str.Trim();
            if (trimmed.Length >= 2 && ((trimmed.StartsWith("\"") && trimmed.EndsWith("\"")) || (trimmed.StartsWith("'") && trimmed.EndsWith("'"))))
            {
                return trimmed.Substring(1, trimmed.Length - 2).Trim();
            }
            return trimmed;
        }

        private static void ParseSpeakerDeclaration(List<SourceLine> lines, ref int index, KtoryFile file)
        {
            var line = lines[index];
            var match = SpeakerDeclarationRegex.Match(line.Text);
            if (!match.Success)
            {
                throw new KtoryException(
                    $"Invalid @speaker declaration '{line.Text}'. Expected format: '@speaker: zh=\"...\" | en=\"...\"' or '@speaker id: zh=\"...\" | en=\"...\"'",
                    line.LineNumber, line.Indent);
            }

            string? id = match.Groups[1].Success ? match.Groups[1].Value : null;
            string mappings = match.Groups[2].Value;

            var speakerDef = new SpeakerDefinition
            {
                Id = id,
                LineNumber = line.LineNumber
            };

            if (!string.IsNullOrEmpty(id))
            {
                speakerDef.Aliases.Add(id!);
            }

            var segments = mappings.Split('|');
            foreach (var rawSeg in segments)
            {
                var seg = rawSeg.Trim();
                if (string.IsNullOrEmpty(seg)) continue;

                int eqIdx = seg.IndexOf('=');
                if (eqIdx < 0) eqIdx = seg.IndexOf(':');
                if (eqIdx < 0)
                {
                    throw new KtoryException(
                        $"Invalid speaker mapping segment '{seg}' in line '{line.Text}'. Expected format: lang=\"name\" or lang=name",
                        line.LineNumber, line.Indent);
                }

                string lang = seg.Substring(0, eqIdx).Trim();
                string val = seg.Substring(eqIdx + 1).Trim();
                val = Unquote(val);

                if (string.IsNullOrEmpty(lang) || string.IsNullOrEmpty(val))
                {
                    throw new KtoryException(
                        $"Speaker mapping '{seg}' contains empty language or name in line '{line.Text}'.",
                        line.LineNumber, line.Indent);
                }

                speakerDef.DisplayNames[lang] = val;
                speakerDef.Aliases.Add(val);
                file.HasLocalization = true;
            }

            if (speakerDef.DisplayNames.Count == 0)
            {
                throw new KtoryException(
                    $"Speaker declaration '{line.Text}' must define at least one non-empty localized name.",
                    line.LineNumber, line.Indent + 1);
            }

            index++;
            while (index < lines.Count && lines[index].Indent > line.Indent)
            {
                var child = lines[index];
                RejectLanguageDeclaration(child, child.Text);
                if (!TagParser.TryParseTagSequence(child.Text, 0, out var defaults, out _))
                    throw new KtoryException("A speaker default block accepts only decorator lines.", child.LineNumber, child.Indent + 1);
                child.LocateSuffixTags(defaults, child.Text);
                speakerDef.DefaultTags.AddRange(defaults);
                index++;
            }
            if (index < lines.Count && lines[index].Indent == line.Indent && lines[index].Text.StartsWith("."))
                throw new KtoryException("Speaker default decorators must be indented below the declaration.", lines[index].LineNumber, lines[index].Indent + 1);
            file.AddSpeaker(speakerDef);
        }

        private void ParseOptionLabelVariant(string rawLabel, ContainerItem item, KtoryFile file, SourceLine line)
        {
            if (rawLabel.StartsWith("@")) RejectLanguageDeclaration(line, rawLabel);
            var match = OptionVariantRegex.Match(rawLabel);
            if (match.Success)
            {
                file.HasLocalization = true;
                string locale = match.Groups[1].Value.Trim();
                string text = match.Groups[2].Value.Trim();
                text = Unquote(text);
                item.LabelVariants[locale] = _rawText.Desugar(text, line.LineNumber, out var segments);
                item.LabelVariantSegments.Remove(locale);
                if (segments != null) item.LabelVariantSegments[locale] = segments;
            }
            else
            {
                string text = Unquote(rawLabel);
                item.LabelVariants[""] = _rawText.Desugar(text, line.LineNumber, out var segments);
                item.LabelVariantSegments.Remove("");
                if (segments != null) item.LabelVariantSegments[""] = segments;
            }
        }

        private StepNode ParseDirectiveOrContainer(List<SourceLine> lines, ref int index, KtoryFile file)
        {
            var line = lines[index];
            int lineIndent = line.Indent;

            // Extract guard condition if present at start of line
            string text = line.Text;
            string? guard = null;
            var guardMatch = GuardConditionRegex.Match(text);
            if (guardMatch.Success)
            {
                guard = guardMatch.Groups[1].Value.Trim();
                text = guardMatch.Groups[2].Value.Trim();
            }

            // Parse directive name and tags on the # line
            // e.g. #do .camera_shake(0.5) or #choice.loop.timeout(0) or #
            string rest = text.Substring(1).TrimStart();
            string name;
            int tagStart = rest.IndexOf('.');

            if (tagStart >= 0)
            {
                name = rest.Substring(0, tagStart).Trim();
                rest = rest.Substring(tagStart);
            }
            else
            {
                // Might be "#do" or "#choice" without tags, or "#"
                int spaceIdx = rest.IndexOf(' ');
                if (spaceIdx >= 0)
                {
                    name = rest.Substring(0, spaceIdx).Trim();
                    rest = rest.Substring(spaceIdx);
                }
                else
                {
                    name = rest.Trim();
                    rest = string.Empty;
                }
            }

            var lineTags = line.ParseSuffixTags(rest);
            index++;

            // Peek next lines to see if there are indented '*' or '+' items
            bool hasContainerItems = false;
            int peek = index;
            while (peek < lines.Count && lines[peek].Indent > lineIndent)
            {
                var peekText = lines[peek].Text;
                // If it's a decorator line, continue peeking
                if (peekText.StartsWith("."))
                {
                    peek++;
                    continue;
                }
                // Check if it's an item: * [label] or + [label]
                if (ItemRegex.IsMatch(peekText))
                {
                    hasContainerItems = true;
                    break;
                }
                break;
            }

            if (hasContainerItems)
            {
                // It's a ContainerStep!
                var container = new ContainerStep
                {
                    LineNumber = line.LineNumber,
                    Name = string.IsNullOrEmpty(name) ? "choice" : name,
                    GuardCondition = guard,
                    GuardExpressionSource = guardMatch.Success ? guardMatch.Groups[1].Value : null,
                    GuardColumn = line.TrimmedPrefixLength + guardMatch.Groups[1].Index + 1,
                    Tags = lineTags
                };

                // Read container items and any inline decorators
                while (index < lines.Count && lines[index].Indent > lineIndent)
                {
                    var childLine = lines[index];
                    if (childLine.Text.StartsWith("."))
                    {
                        container.Tags.AddRange(childLine.ParseTags());
                        index++;
                        continue;
                    }

                    if (ItemRegex.IsMatch(childLine.Text))
                    {
                        var item = ParseContainerItem(lines, ref index, file);
                        container.Items.Add(item);
                        continue;
                    }

                    break;
                }

                return container;
            }
            else
            {
                // It's an independent DirectiveStep
                var directive = new DirectiveStep
                {
                    LineNumber = line.LineNumber,
                    Name = name,
                    GuardCondition = guard,
                    GuardExpressionSource = guardMatch.Success ? guardMatch.Groups[1].Value : null,
                    GuardColumn = line.TrimmedPrefixLength + guardMatch.Groups[1].Index + 1,
                    Tags = lineTags
                };

                AttachFollowingTags(lines, ref index, directive, lineIndent);
                return directive;
            }
        }

        private ContainerItem ParseContainerItem(List<SourceLine> lines, ref int index, KtoryFile file)
        {
            var line = lines[index];
            int itemIndent = line.Indent;
            var match = ItemRegex.Match(line.Text);
            char marker = match.Groups[1].Value[0];
            string content = match.Groups[2].Value.Trim();
            index++;

            var item = new ContainerItem
            {
                Id = "option-" + line.LineNumber.ToString(System.Globalization.CultureInfo.InvariantCulture),
                LineNumber = line.LineNumber,
                Marker = marker
            };

            // Check if there is a guard condition in the item: e.g. ? {expr} [label]
            var guardMatch = GuardConditionRegex.Match(content);
            if (guardMatch.Success)
            {
                item.GuardExpressionSource = guardMatch.Groups[1].Value;
                item.GuardCondition = item.GuardExpressionSource.Trim();
                item.GuardColumn = line.TrimmedPrefixLength + match.Groups[2].Index + guardMatch.Groups[1].Index + 1;
                content = guardMatch.Groups[2].Value.Trim();
            }

            // Extract all [label] variants from the marker line if present
            while (!content.StartsWith("->", StringComparison.Ordinal) &&
                   !content.StartsWith("=>", StringComparison.Ordinal))
            {
                int labelStart = content.IndexOf('[');
                int labelEnd = content.IndexOf(']');
                if (labelStart >= 0 && labelEnd > labelStart)
                {
                    string rawLabel = content.Substring(labelStart + 1, labelEnd - labelStart - 1).Trim();
                    ParseOptionLabelVariant(rawLabel, item, file, line);
                    content = content.Substring(labelEnd + 1).Trim();
                }
                else
                {
                    break;
                }
            }

            // Check target jump on the same line: e.g. => Sub_OpenDrawer or -> break or -> Label
            if (content.StartsWith("->") || content.StartsWith("=>"))
            {
                item.TargetJump = ParseControlFlowString(content, line.LineNumber);
            }
            else if (content.StartsWith("."))
            {
                // Trailing tags on the item line
                item.Tags.AddRange(line.ParseSuffixTags(content));
            }

            bool inHead = (item.TargetJump == null && item.InlineSteps.Count == 0);
            string? branchAnchor = item.TargetJump != null ? line.Text : null;

            // Parse children under this item (indent > itemIndent)
            while (index < lines.Count && lines[index].Indent > itemIndent)
            {
                var childLine = lines[index];
                RejectLanguageDeclaration(childLine, childLine.Text);

                // If option line had a jump shorthand, forbid combining it with an indented branch body
                if (item.TargetJump != null)
                {
                    throw new KtoryException(
                        $"Option line jump shorthand '{line.Text.Trim()}' cannot be combined with an indented branch body at line {childLine.LineNumber}. Either use the inline shorthand without a body, or write the control flow statement inside the indented body.",
                        childLine.LineNumber, childLine.Indent);
                }

                if (inHead)
                {
                    // 1. Bracketed label variant: [@en: "Talk to Alice"] or [Talk to Alice]
                    if (childLine.Text.StartsWith("[") && childLine.Text.EndsWith("]"))
                    {
                        string inside = childLine.Text.Substring(1, childLine.Text.Length - 2).Trim();
                        ParseOptionLabelVariant(inside, item, file, childLine);
                        index++;
                        continue;
                    }

                    // 2. Standalone decorator on option
                    if (childLine.Text.StartsWith("."))
                    {
                        item.Tags.AddRange(childLine.ParseTags());
                        index++;
                        continue;
                    }

                    // 3. Any other line begins the branch execution body!
                    inHead = false;
                    branchAnchor = childLine.Text;
                }

                // Now in body:
                // Check if an option label variant illegally appears after branch anchor
                if (childLine.Text.StartsWith("[") && childLine.Text.EndsWith("]") && childLine.Text.Contains("@"))
                {
                    throw new KtoryException(
                        $"Option text variant '{childLine.Text}' cannot appear after branch execution anchor '{branchAnchor}' at line {childLine.LineNumber}. All option text variants and decorators must appear before the first branch statement.",
                        childLine.LineNumber, childLine.Indent);
                }

                // Parse as inline step
                var dummyBlock = new KtoryBlock("inline") { Steps = item.InlineSteps };
                var step = ParseStep(lines, ref index, file, dummyBlock);
                if (step != null)
                {
                    item.InlineSteps.Add(step);
                }
            }

            return item;
        }

        private TextStep ParseTextStep(List<SourceLine> lines, ref int index, KtoryFile file)
        {
            var line = lines[index];
            int lineIndent = line.Indent;
            string text = line.Text;
            string? guard = null;

            var guardMatch = GuardConditionRegex.Match(text);
            if (guardMatch.Success)
            {
                guard = guardMatch.Groups[1].Value.Trim();
                text = guardMatch.Groups[2].Value.Trim();
            }

            string? speaker;
            string? content;

            // First colon rule: find first ':' or '：'
            int halfColon = text.IndexOf(':');
            int fullColon = text.IndexOf('：');
            int colonIndex = -1;
            if (halfColon >= 0 && fullColon >= 0) colonIndex = Math.Min(halfColon, fullColon);
            else if (halfColon >= 0) colonIndex = halfColon;
            else if (fullColon >= 0) colonIndex = fullColon;

            if (colonIndex >= 0)
            {
                speaker = text.Substring(0, colonIndex).Trim();
                content = text.Substring(colonIndex + 1).Trim();
                if (string.IsNullOrEmpty(speaker)) speaker = null; // Narration
            }
            else
            {
                // Syntactic sugar narration: line without colon and without reserved macro prefix
                speaker = null;
                content = text;
            }

            var textStep = new TextStep
            {
                LineNumber = line.LineNumber,
                Speaker = speaker,
                GuardCondition = guard,
                GuardExpressionSource = guardMatch.Success ? guardMatch.Groups[1].Value : null,
                GuardColumn = line.TrimmedPrefixLength + guardMatch.Groups[1].Index + 1
            };

            // If content is present on the same line, check if it has trailing tags or is pure content
            if (!string.IsNullOrEmpty(content))
            {
                // Check if content ends with decorators, e.g. "Some text .emotion(smile)"
                // Note: decorators must be separated by whitespace and start with .tag
                ExtractTrailingTags(line, ref content, textStep.Tags);
                textStep.TextVariants[""] = _rawText.Desugar(content, line.LineNumber, out var segments);
                if (segments != null) textStep.TextVariantSegments[""] = segments;
            }

            index++;

            // Check subsequent indented lines for @locale: variants and .tags
            while (index < lines.Count && lines[index].Indent > lineIndent)
            {
                var nextLine = lines[index];
                RejectLanguageDeclaration(nextLine, nextLine.Text);
                if (nextLine.Text.StartsWith("."))
                {
                    textStep.Tags.AddRange(nextLine.ParseTags());
                    index++;
                    continue;
                }

                var locMatch = LocaleVariantRegex.Match(nextLine.Text);
                if (locMatch.Success)
                {
                    file.HasLocalization = true;
                    string locale = locMatch.Groups[1].Value.Trim();
                    string locContent = locMatch.Groups[2].Value.Trim();
                    ExtractTrailingTags(nextLine, ref locContent, textStep.Tags);
                    textStep.TextVariants[locale] = _rawText.Desugar(locContent, nextLine.LineNumber, out var segments);
                    textStep.TextVariantSegments.Remove(locale);
                    if (segments != null) textStep.TextVariantSegments[locale] = segments;
                    index++;
                    continue;
                }

                // If it is another unhandled line indented under dialogue, break out
                break;
            }

            return textStep;
        }

        private static void ExtractTrailingTags(SourceLine line, ref string content, List<TagData> targetTags)
        {
            if (LexicalScanner.TryExtractTrailingTags(content, out string cleanText, out var extractedTags))
            {
                line.LocateSuffixTags(extractedTags, content);
                content = cleanText;
                targetTags.AddRange(extractedTags);
            }
        }

        private static ControlFlowStep ParseControlFlow(SourceLine line)
        {
            return ParseControlFlowString(line.Text, line.LineNumber);
        }

        private static ControlFlowStep ParseControlFlowString(string text, int lineNumber)
        {
            string trimmed = text.Trim();
            if (trimmed.StartsWith("=>"))
            {
                string dest = trimmed.Substring(2).Trim();
                return new ControlFlowStep(ControlFlowType.Call, dest) { LineNumber = lineNumber };
            }

            if (trimmed.StartsWith("->"))
            {
                string dest = trimmed.Substring(2).Trim();
                if (string.Equals(dest, "return", StringComparison.OrdinalIgnoreCase))
                    return new ControlFlowStep(ControlFlowType.Return) { LineNumber = lineNumber };
                if (string.Equals(dest, "break", StringComparison.OrdinalIgnoreCase))
                    return new ControlFlowStep(ControlFlowType.Break) { LineNumber = lineNumber };
                if (string.Equals(dest, "end", StringComparison.OrdinalIgnoreCase))
                    return new ControlFlowStep(ControlFlowType.End) { LineNumber = lineNumber };

                return new ControlFlowStep(ControlFlowType.Jump, dest) { LineNumber = lineNumber };
            }

            throw new KtoryException($"Unrecognized control flow statement: '{text}'", lineNumber, 1);
        }

        private static void AttachFollowingTags(List<SourceLine> lines, ref int index, StepNode step, int anchorIndent)
        {
            // A dedent may leave this branch or named section. Let its owning
            // block resolve the decorator instead of consuming it across that boundary.
            while (index < lines.Count && lines[index].Indent >= anchorIndent && lines[index].Text.StartsWith("."))
            {
                step.Tags.AddRange(lines[index].ParseTags());
                index++;
            }
        }

        private List<SourceLine> PreprocessLines(string source)
        {
            var result = new List<SourceLine>();
            using var reader = new StringReader(source);
            string? lineStr;
            int lineNum = 0;
            bool inFileHeader = true;

            while ((lineStr = reader.ReadLine()) != null)
            {
                lineNum++;
                int startLine = lineNum;
                string raw = lineStr;

                // Raw spans must be protected before comments, indentation or structural headers.
                // Directive arguments and declarations keep their existing string syntax.
                string head = raw.TrimStart();
                bool tagCheckMetadata = inFileHeader && TagCheckRegex.IsMatch(head);
                var guard = GuardConditionRegex.Match(head);
                if (guard.Success) head = guard.Groups[2].Value.TrimStart();
                bool textLine = !head.StartsWith("#") && !head.StartsWith(".") &&
                    !head.StartsWith("->") && !head.StartsWith("=>") && !head.StartsWith("===") &&
                    !head.StartsWith("@speaker") && !LanguageDeclarationRegex.IsMatch(head) && !tagCheckMetadata;
                List<(int Offset, int Line, int Column)>? rawSpanEnds = null;
                string uncommented = textLine
                    ? _rawText.ProtectLine(raw, reader, ref lineNum, out rawSpanEnds)
                    : LexicalScanner.StripComment(raw);
                if (string.IsNullOrWhiteSpace(uncommented))
                {
                    continue; // Skip blank lines and pure comments
                }

                // Calculate indentation: 1 tab = 2 spaces
                int indent = 0;
                for (int i = 0; i < raw.Length; i++)
                {
                    if (raw[i] == ' ') indent++;
                    else if (raw[i] == '\t') indent += 2;
                    else break;
                }

                string leftTrimmed = uncommented.TrimStart();
                inFileHeader = inFileHeader && (tagCheckMetadata || LanguageDeclarationRegex.IsMatch(leftTrimmed));
                result.Add(new SourceLine
                {
                    LineNumber = startLine,
                    Indent = indent,
                    Text = leftTrimmed.TrimEnd(),
                    TrimmedPrefixLength = uncommented.Length - leftTrimmed.Length,
                    RawSpanEnds = rawSpanEnds
                });
            }

            return result;
        }
    }
}
