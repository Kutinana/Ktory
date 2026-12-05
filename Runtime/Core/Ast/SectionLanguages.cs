namespace Ktory.Core.Ast
{
    /// <summary>Script language settings. A null value leaves that setting unspecified.</summary>
    public sealed class SectionLanguages
    {
        public string? DefaultLanguage { get; internal set; }
        public string? PrimaryLanguage { get; internal set; }
        /// <summary>A locale or "off" to explicitly disable secondary output.</summary>
        public string? SecondaryLanguage { get; internal set; }
    }
}
