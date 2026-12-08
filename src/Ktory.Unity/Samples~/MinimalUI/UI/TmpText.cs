using System.Collections.Generic;
using System.Text;
using Ktory.Core.Ast;
using Ktory.Core.Runtime;

namespace Ktory.Unity.MinimalUI
{
    public static class TmpText
    {
        public static string Format(ResolvedLocalizedValue value) => Format(value, null);

        internal static string Format(ResolvedLocalizedValue value, List<(int Offset, double Seconds)> pauses)
        {
            if (value == null) return "";
            if (value.Segments == null) return value.Content;
            var result = new StringBuilder();
            Stack<string> readings = null;
            foreach (var segment in value.Segments)
            {
                switch (segment.Kind)
                {
                    case TextSegmentKind.Text:
                        if (segment.IsLiteral) AppendLiteral(result, segment.Content);
                        else result.Append(segment.Content);
                        break;
                    case TextSegmentKind.Tag:
                        var tag = segment.Tag;
                        if (tag == null) break;
                        switch (tag.Name)
                        {
                            case "wait":
                                // This sample has no implicit punctuation delay at this boundary.
                                pauses?.Add((result.Length, tag.GetNamed<double>("seconds", tag.GetPositional<double>(0))));
                                break;
                            case "b":
                            case "i":
                            case "s":
                                result.Append('<').Append(tag.Name).Append('>');
                                break;
                            case "ruby":
                                readings ??= new Stack<string>();
                                readings.Push(tag.GetNamed<string>("text", tag.GetPositional<string>(0, "")) ?? "");
                                break;
                        }
                        break;
                    case TextSegmentKind.EndTag:
                        switch (segment.Name)
                        {
                            case "b":
                            case "i":
                            case "s":
                                result.Append("</").Append(segment.Name).Append('>');
                                break;
                            case "ruby" when readings != null && readings.Count > 0:
                                // TMP can display the reading in superscript beside its base.
                                result.Append("<sup>(");
                                AppendLiteral(result, readings.Pop());
                                result.Append(")</sup>");
                                break;
                        }
                        break;
                }
            }
            return result.ToString();
        }

        private static void AppendLiteral(StringBuilder result, string content)
        {
            // Isolate each '<' so even a literal closing tag cannot end the wrapper.
            result.Append("<noparse>");
            result.Append(content.Replace("<", "</noparse><noparse><</noparse><noparse>"));
            result.Append("</noparse>");
        }
    }
}
