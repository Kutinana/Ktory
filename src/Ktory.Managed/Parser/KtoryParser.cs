using System;
using Ktory.Core.Ast;
using Ktory.Core.Runtime;

namespace Ktory.Core.Parser
{
    /// <summary>Parses a script with the native core and returns an editable managed AST.</summary>
    public class KtoryParser
    {
        public static KtoryFile Parse(string source)
        {
            if (source == null) throw new ArgumentNullException(nameof(source));
            return NativeScript.Decode(NativeApi.Parse(source));
        }
    }
}
