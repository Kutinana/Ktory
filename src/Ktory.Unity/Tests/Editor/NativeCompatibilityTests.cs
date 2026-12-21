using System.Collections.Generic;
using Ktory.Core.Ast;
using Ktory.Core.Parser;
using Ktory.Core.Runtime;
using NUnit.Framework;

namespace Ktory.Unity.Editor.Tests
{
    public class NativeCompatibilityTests
    {
        [Test]
        public void OnlyMainAcceptsInputAndRestartDiscardsTheOldController()
        {
            const string source = "#.track(source=Aside)\n: Main\n: Next\n=== Aside ===\n  : Echo\n  -> end";
            using var seq = new KtorySequencer(KtoryParser.Parse(source));
            var policy = new MultiTrackPresentationController(seq);
            seq.Start();
            policy.Synchronize();
            var main = seq.GetActivePresentations()[0];
            var retained = seq.GetRetainedPresentations();
            var aux = retained[0].IsMain ? retained[1] : retained[0];
            Assert.IsNull(policy.GetController(aux.LaneId));
            var controller = policy.GetController(main.LaneId)!;
            policy.NotifyPrintingFinished(aux.Token);
            Assert.AreEqual(PresentationPhase.Printing, controller.Phase);
            seq.Start();
            policy.Synchronize();
            var current = seq.CurrentPresentationToken;
            Assert.AreNotEqual(main.Token, current);
            Assert.AreNotSame(controller, policy.GetController(main.LaneId));
            policy.NotifyPrintingFinished(main.Token);
            policy.HandleUserClick(main.Token);
            policy.UpdatePresentation(1, main.Token);
            Assert.AreEqual(PresentationPhase.Printing, policy.GetController(main.LaneId)!.Phase);
            policy.NotifyPrintingFinished(current);
            policy.HandleUserClick(current);
            Assert.AreEqual("Next", seq.CurrentPayload!.Content);
            seq.Step();
            policy.Synchronize();
            Assert.IsNull(policy.GetController(main.LaneId));
        }

        [Test]
        public void ClearingPrimaryRequestRestoresUnlabelledTextAndChoice()
        {
            var file = KtoryParser.Parse("@speaker saki: zh=祥子\nsaki: Original\n  @en: Translation\n#choice\n  + [Continue]");
            Assert.IsNull(file.DefaultLang);
            using var seq = new KtorySequencer(file);
            Assert.IsNull(seq.RequestedLanguage);
            seq.Start();
            var token = seq.CurrentPresentationToken;
            Assert.IsNull(seq.DefaultLanguage);
            Assert.IsNull(seq.RequestedLanguage);
            Assert.IsNull(seq.CurrentPayload!.ActualLanguage);
            Assert.AreEqual("zh", seq.CurrentPayload.SpeakerActualLanguage);
            seq.SetLanguage("en", token);
            Assert.AreEqual("en", seq.RequestedLanguage);
            Assert.AreEqual("Translation", seq.CurrentPayload.Content);
            seq.SetLanguage(null, token);
            Assert.AreEqual(token, seq.CurrentPresentationToken);
            Assert.IsNull(seq.RequestedLanguage);
            Assert.IsNull(seq.CurrentPayload.RequestedLanguage);
            Assert.IsNull(seq.CurrentPayload.ActualLanguage);
            Assert.AreEqual("Original", seq.CurrentPayload.Content);
            Assert.AreEqual("saki", seq.CurrentPayload.SpeakerId);
            Assert.AreEqual("祥子", seq.CurrentPayload.Speaker);
            seq.Step(token);
            var option = seq.CurrentChoice!.Options[0];
            Assert.IsNull(option.RequestedLanguage);
            Assert.IsNull(option.ActualLanguage);
        }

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

        [Test]
        public void EditableConditionalAstKeepsInlineSegmentsAndRestoresItsBranchCursor()
        {
            const string source = "#if first\n  : <.b>First</.b><.wait(0)>\n  => Side\n  : Return\n" +
                "#elif second\n  : Second\n#else\n  : Fallback\n#choice\n  #if first\n    + [Enter]\n" +
                "  + [Leave]\n-> end\n=== Side ===\n  : Called\n  -> return";
            var file = KtoryParser.Parse(source);
            var conditional = (ConditionalStep)file.RootBlock.Steps[0];
            Assert.AreEqual("second", conditional.Branches[1].Expression);
            var display = ((TextStep)conditional.Branches[0].Steps[0]).TextVariantSegments[""];
            Assert.AreEqual(TextSegmentKind.EndTag, display[2].Kind);
            Assert.AreEqual("b", display[2].Name);
            var choice = (ContainerStep)file.RootBlock.Steps[1];
            Assert.AreEqual((0, 1), choice.Conditions[0].Branches[0].ChoiceRange);

            using var seq = new KtorySequencer(file);
            seq.Start();
            var pending = seq.GetPendingEvaluations();
            Assert.AreEqual(2, pending.Count);
            var oldSession = seq.CurrentSessionId;
            seq.ProvideEvaluations(oldSession, new Dictionary<long, bool> { [pending[1].RequestId] = true });
            var waiting = seq.RestoreSnapshot(seq.ExportSnapshot());
            Assert.AreNotEqual(oldSession, seq.CurrentSessionId);
            Assert.AreEqual(2, waiting.Turn.EvaluationRequests.Count);
            Assert.AreEqual(seq.CurrentSessionId, waiting.Turn.EvaluationRequests[0].SessionId);
            Assert.AreEqual("first", waiting.Turn.EvaluationRequests[0].Expression);
            seq.ProvideEvaluations(seq.CurrentSessionId, new Dictionary<long, bool>
            {
                [waiting.Turn.EvaluationRequests[0].RequestId] = true,
                [waiting.Turn.EvaluationRequests[1].RequestId] = true
            });
            Assert.AreEqual("First", seq.CurrentPayload!.Content);
            Assert.AreEqual(TextSegmentKind.Tag, seq.CurrentPayload.Text.Primary.Segments![3].Kind);
            seq.Step();
            Assert.AreEqual("Called", seq.CurrentPayload.Content);
            Assert.AreSame(conditional.Branches[0].Steps, seq.CallStack.Peek().Steps);
            var save = seq.ExportSnapshot();
            seq.Step();
            Assert.AreEqual("Return", seq.CurrentPayload.Content);
            seq.RestoreSnapshot(save);
            seq.Step();
            Assert.AreEqual("Return", seq.CurrentPayload.Content);
        }
    }
}
