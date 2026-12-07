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

        [Test]
        public void IncrementalStateRestoresConsumedOptionsAndReleasesOnlyTheAddressedDisplay()
        {
            const string source = "#choice\n  * [Go]\n    #.track(source=Aside).await\n    : Arrival\n    : Next\n-> end\n=== Aside ===\n  : Text";
            using var seq = new KtorySequencer(KtoryParser.Parse(source));
            seq.Start();
            var before = seq.ExportSnapshot();
            var id = seq.CurrentChoice!.Options[0].Id;
            seq.SubmitChoice(id, seq.CurrentPresentationToken);
            CollectionAssert.AreEquivalent(new[] { id }, seq.VisitedItemIds);
            var retained = seq.GetRetainedPresentations();
            Assert.AreEqual(2, retained.Count);
            var auxiliary = retained[0].IsMain ? retained[1] : retained[0];
            seq.CurrentPayload!.Content = "edited public projection";
            Assert.AreEqual("Arrival", seq.GetActivePresentations()[0].Payload!.Content);
            seq.VisitedItemIds.Remove(id);
            seq.VisitedItemIds.Add("edited public set");
            seq.ReleaseOutput(auxiliary.Token);
            CollectionAssert.AreEquivalent(new[] { id }, seq.VisitedItemIds);
            Assert.AreEqual("Arrival", seq.CurrentPayload.Content);
            Assert.AreEqual(1, seq.GetRetainedPresentations().Count);
            Assert.IsTrue(seq.GetRetainedPresentations()[0].IsMain);
            Assert.AreEqual(2, retained.Count);
            var main = seq.CurrentPresentationToken;
            seq.RestoreSnapshot(before);
            Assert.IsEmpty(seq.VisitedItemIds);
            Assert.IsNotNull(seq.CurrentChoice);
            seq.ReleaseOutput(main);
            Assert.AreEqual(1, seq.GetRetainedPresentations().Count);
            Assert.AreEqual(seq.CurrentPresentationToken, seq.GetRetainedPresentations()[0].Token);
        }
    }
}
