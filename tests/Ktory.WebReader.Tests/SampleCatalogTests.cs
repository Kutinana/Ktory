using Ktory.Core.Parser;

namespace Ktory.WebReader.Tests;

public class SampleCatalogTests
{
    [Fact]
    public void HttpReaderLoadsItsSampleDeclaration()
    {
        var declarations = Assert.IsType<KtoryTagDeclarations>(SampleScripts.LoadTagDeclarations());
        var sample = Assert.Single(SampleScripts.Catalog);
        Assert.Equal("磷光", sample.Key);
        Assert.Equal(File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "samples", "sample.ktr")), sample.Value);
        var script = sample.Value;
        Assert.Empty(KtoryLinter.Analyze(script, declarations));
        Assert.Equal("KTR_W007", Assert.Single(KtoryLinter.Analyze("#.unlisted", declarations)).Code);
        Assert.Empty(KtoryLinter.Analyze("@tagCheck: off\n#.unlisted", declarations));
    }
}
