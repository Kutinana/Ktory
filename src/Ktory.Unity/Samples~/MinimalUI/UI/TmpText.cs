using System.Text;
using Ktory.Core.Runtime;

namespace Ktory.Unity.MinimalUI
{
    public static class TmpText
    {
        public static string Format(ResolvedLocalizedValue value)
        {
            if (value == null) return "";
            if (value.Segments == null) return value.Content;
            var result = new StringBuilder();
            foreach (var segment in value.Segments)
            {
                if (!segment.IsLiteral) result.Append(segment.Content);
                // A literal closing tag must not terminate the wrapper. Split every '<'
                // into its own no-parse span so no literal tag can be recognized.
                else
                {
                    result.Append("<noparse>");
                    result.Append(segment.Content.Replace("<", "</noparse><noparse><</noparse><noparse>"));
                    result.Append("</noparse>");
                }
            }
            return result.ToString();
        }
    }
}
