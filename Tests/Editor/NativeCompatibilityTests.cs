using Ktory.Core.Ast;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;
using NUnit.Framework;

namespace Ktory.Unity.Editor.Tests
{
    public class NativeCompatibilityTests
    {
        [Test]
        public void StandaloneSequencerUsesEditedPublicAstAndExplicitOptionIds()
        {
            var file = KtoryParser.Parse("@defaultLang: en\n#choice\n  + [Choose]\n    : original");
            var menu = (ContainerStep)file.RootBlock.Steps[0];
            var option = menu.Items[0];
            option.Id = "game-option";
            ((TextStep)option.InlineSteps[0]).TextVariants[""] = "edited by host";
            using var seq = new KtorySequencer(file);
            seq.Start();
            Assert.That(seq.CurrentChoice!.Options[0].Id, Is.EqualTo("game-option"));
            seq.SubmitChoice("game-option", seq.CurrentPresentationToken);
            Assert.That(seq.CurrentPayload!.Content, Is.EqualTo("edited by host"));
            Assert.That(seq.CurrentNodeType, Is.EqualTo("TextStep"));
        }
    }
}
