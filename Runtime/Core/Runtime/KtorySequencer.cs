using System;
using System.Collections.Generic;
using Ktory.Core.Ast;
using Ktory.Core.Common;

namespace Ktory.Core.Runtime
{
    public partial class KtorySequencer
    {
        public KtoryFile File { get; }
        public string RequestedLanguage { get; private set; } = "zh";
        public string? DefaultLanguage => File.DefaultLang;

        public ExecutionStatus Status { get => _operationDepth > 0 ? _lane.Status : SessionStatus; private set => _lane.Status = value; }
        public TextPayload? CurrentPayload { get => VisibleLane.Payload; private set => _lane.Payload = value; }
        public ChoicePayload? CurrentChoice { get => VisibleLane.Choice; private set => _lane.Choice = value; }
        public AutoPolicy? ActiveAutoPolicy { get => VisibleLane.AutoPolicy; private set => _lane.AutoPolicy = value; }
        public long CurrentPresentationId { get => VisibleLane.PresentationId; private set => _lane.PresentationId = value; }
        private long _presentationCounter = 0;

        /// <summary>
        /// Maximum number of internal transitions / instructions allowed during a single Advance() call.
        /// Guards against infinite loops that do not yield content or choices (e.g. infinite jumps without beats).
        /// Default is 10,000.
        /// </summary>
        public int MaxInstructionBudgetPerAdvance { get; set; } = 10000;

        // Session state
        public HashSet<string> VisitedItemIds { get; } = new HashSet<string>(StringComparer.OrdinalIgnoreCase);
        public Stack<CallFrame> CallStack => VisibleLane.CallStack;

        // Active loop stack: (LoopContext, ResumeFrame, CallStackDepthAtEntry)
        private Stack<(LoopContext Loop, CallFrame ResumeFrame, int CallStackDepth)> _activeLoops => _lane.ActiveLoops;
        public int ActiveLoopCount => VisibleLane.ActiveLoops.Count;

        // Current execution pointer
        private KtoryBlock _currentBlock { get => _lane.Block; set => _lane.Block = value; }
        private List<StepNode> _currentSteps { get => _lane.Steps; set => _lane.Steps = value; }
        private int _currentStepIndex { get => _lane.StepIndex; set => _lane.StepIndex = value; }
        private StepNode? _currentStep { get => _lane.Step; set => _lane.Step = value; }

        public KtorySequencer(KtoryFile file)
        {
            File = file ?? throw new ArgumentNullException(nameof(file));
            RequestedLanguage = DefaultLanguage ?? "zh";
            // Public AST inputs (including deserialized files) receive the same load-time
            // validation as text parsing, before any narrative side effect can execute.
            Parser.KtoryValidator.Validate(File);
            File.BindSectionLanguages();
            File.BindLexicalAutoScopes();
            ResetExecutionLanes();
            _currentBlock = file.RootBlock;
            _currentSteps = _currentBlock.Steps;
            _currentStepIndex = 0;
        }

        public TurnResult Start(string? entryLabel = null, string? requestedLocale = null, string? secondaryLocale = null)
            => CollectTurn(() =>
            {
                ResetExecutionLanes();
                ExecuteLaneOperation(_rootLane, () => StartCore(entryLabel, requestedLocale, secondaryLocale), startingSession: true);
            });

        private void StartCore(string? entryLabel = null, string? requestedLocale = null, string? secondaryLocale = null)
        {
            BeginSession();
            _reportedFallbackWarnings.Clear();
            _currentStep = null;
            _sectionLanguageOutputs.Clear();
            _requestedLocale = requestedLocale;
            RequestedLanguage = requestedLocale ?? DefaultLanguage ?? "zh";
            SecondaryLanguage = NormalizeSecondaryLanguage(secondaryLocale);
            VisitedItemIds.Clear();
            CallStack.Clear();
            _activeLoops.Clear();
            ActiveAutoPolicy = null;
            CurrentPayload = null;
            CurrentChoice = null;
            _presentationCounter = 0;
            CurrentPresentationId = 0;

            if (!string.IsNullOrEmpty(entryLabel))
            {
                if (!File.TryGetBlock(entryLabel, out var block))
                {
                    throw new KtoryException($"Entry section '=== {entryLabel} ===' not found in file.");
                }
                _currentBlock = block;
                _currentSteps = block.Steps;
                _currentStepIndex = 0;
            }
            else
            {
                // Named sections require an explicit entry, jump or call, even when root is empty.
                _currentBlock = File.RootBlock;
                _currentSteps = _currentBlock.Steps;
                _currentStepIndex = 0;
            }

            Status = ExecutionStatus.Ready;
            Advance();
        }

        /// <summary>
        /// Synchronous compatibility input. For delayed work capture CurrentPresentationToken
        /// and use Step(token); a numeric presentation id alone cannot identify a session.
        /// </summary>
        public TurnResult Step(long? expectedPresentationId = null)
            => ExecuteInput(nameof(Step), expectedPresentationId, StepCore);

        private void StepCore()
        {
            if (Status == ExecutionStatus.Completed)
            {
                return;
            }

            if (Status == ExecutionStatus.AwaitingChoice)
            {
                throw new KtoryControlFlowException("Cannot advance with Step() while awaiting choice selection. SubmitChoice must be used.");
            }

            if (Status != ExecutionStatus.SuspendedAtBeat && Status != ExecutionStatus.Ready)
            {
                return;
            }

            Advance();
        }

        /// <summary>Synchronous compatibility input; asynchronous choices must carry the full presentation token.</summary>
        public TurnResult SubmitChoice(string choiceIdentifier, long? expectedPresentationId = null)
            => ExecuteInput(nameof(SubmitChoice), expectedPresentationId, () => SubmitChoiceCore(choiceIdentifier));

        private void SubmitChoiceCore(string choiceIdentifier)
        {
            if (Status != ExecutionStatus.AwaitingChoice || CurrentChoice == null)
            {
                throw new KtoryControlFlowException("Not currently awaiting a choice submission.");
            }

            // Find matching item by Id or Label
            ChoiceOption? matchedOption = null;
            ContainerItem? matchedItem = null;

            if (_currentStep is ContainerStep container)
            {
                for (int i = 0; i < CurrentChoice.Options.Count; i++)
                {
                    var item = container.Items[i];
                    string label = CurrentChoice.Options[i].Label;
                    if (string.Equals(item.Id, choiceIdentifier, StringComparison.OrdinalIgnoreCase) ||
                        string.Equals(label, choiceIdentifier, StringComparison.OrdinalIgnoreCase) ||
                        string.Equals($"[{label}]", choiceIdentifier, StringComparison.OrdinalIgnoreCase))
                    {
                        matchedItem = item;
                        matchedOption = CurrentChoice.Options[i];
                        break;
                    }
                }
            }

            if (matchedItem == null)
            {
                throw new KtoryException($"Choice item '{choiceIdentifier}' not found in container.");
            }

            if ((matchedItem.IsOneTime && VisitedItemIds.Contains(matchedItem.Id)) || (matchedOption != null && !matchedOption.CanSelect))
            {
                throw new KtoryControlFlowException($"Choice item '{choiceIdentifier}' is consumed or not selectable.");
            }

            Trace(ExecutionTraceKind.Choice, matchedItem.Id + ": " + matchedOption?.Label, matchedItem.LineNumber);

            // Mark single-use item as visited in session
            if (matchedItem.IsOneTime)
            {
                VisitedItemIds.Add(matchedItem.Id);
            }

            // Dispatch item tags
            if (matchedItem.Tags.Count > 0)
            {
                DispatchTags(matchedItem.Tags, matchedItem.LineNumber);
            }

            CurrentChoice = null;

            // Handle branch: TargetJump vs InlineSteps
            if (matchedItem.TargetJump != null)
            {
                ExecuteControlFlow(matchedItem.TargetJump, _currentStep as ContainerStep);
                if (Status == ExecutionStatus.Completed)
                {
                    return;
                }
                Advance();
            }
            else if (matchedItem.InlineSteps.Count > 0)
            {
                // Case C: Inline steps
                var sourceContainer = _currentStep as ContainerStep;
                bool isLoop = sourceContainer?.IsLoop == true;

                // Push return frame for after inline steps finish
                var resumeFrame = new CallFrame(_currentBlock, _currentStepIndex, _currentSteps, CallFrameType.InlineBranch, _activeLoops.Count)
                {
                    SourceContainer = sourceContainer,
                    ReturnToContainer = isLoop,
                    SavedAutoPolicy = ActiveAutoPolicy
                };
                CallStack.Push(resumeFrame);

                // Switch to inline steps
                _currentSteps = matchedItem.InlineSteps;
                _currentStepIndex = 0;
                Advance();
            }
            else
            {
                // No jump and no inline steps
                var sourceContainer = _currentStep as ContainerStep;
                if (sourceContainer?.IsLoop == true)
                {
                    // Re-enter loop container
                    _currentStepIndex--; // keep at container
                    Advance();
                }
                else
                {
                    Advance();
                }
            }
        }

        public TurnResult Break() => ExecuteInput(nameof(Break), null, BreakCore);

        private void BreakCore()
        {
            Trace(ExecutionTraceKind.Jump, "Host break");
            ApplyBreak();
            Advance();
        }

        private IEnumerable<PendingEvaluation> AdvanceCore()
        {
            if (Status == ExecutionStatus.Completed)
            {
                yield break;
            }

            CurrentPayload = null;
            CurrentChoice = null;
            CurrentPresentationId = 0;
            _reportedFallbackWarnings.Clear();

            int executedInstructions = 0;
            var executionTrail = new Queue<string>();

            while (true)
            {
                if (++_batchInstructions > MaxInstructionBudgetPerBatch || ++executedInstructions > MaxInstructionBudgetPerAdvance)
                {
                    Status = ExecutionStatus.Error;
                    string trail = string.Join(" -> ", executionTrail);
                    throw new KtoryInstructionBudgetExceededException(
                        $"Instruction budget of {(_batchInstructions > MaxInstructionBudgetPerBatch ? MaxInstructionBudgetPerBatch : MaxInstructionBudgetPerAdvance)} exceeded " +
                        $"during {(_batchInstructions > MaxInstructionBudgetPerBatch ? "batch" : "single advance")}. " +
                        $"Possible infinite loop detected in script.\n" +
                        $"Last active block: '{_currentBlock?.Label ?? "Unknown"}', step index: {_currentStepIndex}, line: {_currentStep?.LineNumber}.\n" +
                        $"Recent execution path: {trail}");
                }

                // Check if currently looping a non-container step (TextStep or DirectiveStep)
                if (_activeLoops.Count > 0 && _activeLoops.Peek().Loop.TargetNode is not ContainerStep)
                {
                    var currentLoop = _activeLoops.Peek().Loop;
                    currentLoop.IterationCount++;
                    if (currentLoop.CanLoopAgain())
                    {
                        // Re-enter the node: re-emit content and re-execute modifiers
                        _currentStep = currentLoop.TargetNode;
                        ActiveAutoPolicy = _currentStep.LexicalAutoPolicy;
                        if (ProcessBeatStep(_currentStep)) yield break;
                        continue;
                    }
                    else
                    {
                        // Loop limit reached, break and unwind
                        var (_, _, loopBoundaryDepth) = _activeLoops.Pop();
                        while (CallStack.Count > loopBoundaryDepth)
                        {
                            CallStack.Pop();
                        }
                    }
                }

                // If we've reached the end of the current step list
                if (_currentStepIndex >= _currentSteps.Count)
                {
                    // Case 1: Inline branch ended naturally -> pop inline frame and resume parent steps
                    if (CallStack.Count > 0 && CallStack.Peek().FrameType == CallFrameType.InlineBranch)
                    {
                        Trace(ExecutionTraceKind.Return, "Inline branch completed");
                        var frame = CallStack.Pop();
                        while (_activeLoops.Count > frame.LoopStackDepth)
                        {
                            _activeLoops.Pop();
                        }
                        _currentBlock = frame.Block;
                        _currentSteps = frame.Steps;
                        _currentStepIndex = frame.StepIndex;
                        ActiveAutoPolicy = frame.SavedAutoPolicy;

                        if (frame.ReturnToContainer && frame.SourceContainer != null)
                        {
                            // Loop back to container
                            _currentStepIndex--;
                            if (_currentStepIndex < 0) _currentStepIndex = 0;
                        }
                        continue;
                    }

                    // A child lane never falls through into the enclosing file's root continuation.
                    if (!_lane.IsMain)
                    {
                        Trace(ExecutionTraceKind.End, "Lane completed");
                        CallStack.Clear();
                        _activeLoops.Clear();
                        ActiveAutoPolicy = null;
                        Status = ExecutionStatus.Completed;
                        yield break;
                    }

                    // Case 2: Named section reached natural end -> implicit end per specification:
                    // Clear call stack and active loops, then resume at the first root node following the section.
                    if (!_currentBlock.IsRoot)
                    {
                        Trace(ExecutionTraceKind.End, "Section completed; resume root");
                        ClearActiveLoopsForBlock(_currentBlock);
                        CallStack.Clear();
                        _activeLoops.Clear();
                        ActiveAutoPolicy = null;

                        if (ResumeRootSectionAfter(_currentBlock))
                        {
                            continue;
                        }
                        Status = ExecutionStatus.Completed;
                        yield break;
                    }

                    // Case 3: Root block ended
                    Trace(ExecutionTraceKind.End, "Root completed");
                    CallStack.Clear();
                    _activeLoops.Clear();
                    ActiveAutoPolicy = null;
                    Status = ExecutionStatus.Completed;
                    yield break;
                }

                _currentStep = _currentSteps[_currentStepIndex++];
                ActiveAutoPolicy = _currentStep.LexicalAutoPolicy;

                string desc = _currentStep switch
                {
                    ControlFlowStep cf => $"{cf.FlowType} {(cf.TargetLabel ?? "")}".Trim(),
                    DirectiveStep d => $"#{d.Name}",
                    ContainerStep c => $"container:{c.Name}",
                    TextStep t => $"text:L{t.LineNumber}",
                    _ => _currentStep.GetType().Name
                };
                executionTrail.Enqueue($"{_currentBlock.Label}:L{_currentStep.LineNumber}({desc})");
                if (executionTrail.Count > 10) executionTrail.Dequeue();

                // Auxiliary heads ignore the entire input container, including its guards.
                if (!_lane.IsMain && _currentStep is ContainerStep) continue;

                // Guard evaluation
                if (!string.IsNullOrEmpty(_currentStep.GuardCondition))
                {
                    bool? guardPass = ResolveGuard(_currentStep.GuardCondition!, _currentStep.LineNumber);
                    if (!guardPass.HasValue)
                    {
                        var pending = new PendingEvaluation(this);
                        pending.Add(_currentStep.GuardExpressionSource ?? _currentStep.GuardCondition!,
                            _currentStep.LineNumber, _currentStep.GuardColumn);
                        yield return pending;
                        guardPass = pending.Answers[0];
                    }
                    if (!guardPass.Value) continue;
                }

                // Handle Step types
                switch (_currentStep)
                {
                    case TextStep textStep:
                    {
                        if (textStep.IsLoop)
                        {
                            EnsureLoopContext(textStep);
                        }

                        if (ProcessBeatStep(textStep)) yield break;
                        continue;
                    }

                    case DirectiveStep directiveStep:
                    {
                        // Ordinary directive beats are traced by ProcessBeatStep.
                        if (string.Equals(directiveStep.Name, "AUTO", StringComparison.OrdinalIgnoreCase) ||
                            string.Equals(directiveStep.Name, "AUTO_END", StringComparison.OrdinalIgnoreCase))
                            Trace(ExecutionTraceKind.Node, "#" + directiveStep.Name);

                        // Handle #AUTO macro directive (enters auto scope without observable pause)
                        if (string.Equals(directiveStep.Name, "AUTO", StringComparison.OrdinalIgnoreCase))
                        {
                            if (directiveStep.Tags.Count > 0)
                            {
                                DispatchTags(directiveStep.Tags, directiveStep.LineNumber);
                            }

                            ActiveAutoPolicy = directiveStep.LexicalAutoPolicy;
                            continue;
                        }

                        // Handle #AUTO_END macro directive (leaves auto scope without extra pause)
                        if (string.Equals(directiveStep.Name, "AUTO_END", StringComparison.OrdinalIgnoreCase))
                        {
                            if (directiveStep.Tags.Count > 0)
                            {
                                DispatchTags(directiveStep.Tags, directiveStep.LineNumber);
                            }

                            ActiveAutoPolicy = null;
                            continue;
                        }

                        if (directiveStep.IsLoop)
                        {
                            EnsureLoopContext(directiveStep);
                        }

                        if (ProcessBeatStep(directiveStep)) yield break;
                        continue;
                    }

                    case ContainerStep containerStep:
                    {
                        Trace(ExecutionTraceKind.Node, "#" + containerStep.Name);
                        // Check loop context
                        if (containerStep.IsLoop)
                        {
                            EnsureLoopContext(containerStep);
                            var currentLoop = _activeLoops.Peek().Loop;
                            if (!currentLoop.CanLoopAgain())
                            {
                                // Loop limit reached, break loop
                                var (_, _, loopBoundaryDepth) = _activeLoops.Pop();
                                while (CallStack.Count > loopBoundaryDepth)
                                {
                                    CallStack.Pop();
                                }
                                continue;
                            }
                        }

                        // Only the built-in choice behavior is currently implemented. Other names
                        // retain their identity and use the same fallback, with an observable warning
                        // on each real entry (never on payload refresh or an exhausted loop).
                        if (!string.Equals(containerStep.Name, "choice", StringComparison.OrdinalIgnoreCase))
                        {
                            Trace(ExecutionTraceKind.Warning,
                                $"No handler for container '#{containerStep.Name}' at line {containerStep.LineNumber}; falling back to choice behavior.",
                                containerStep.LineNumber);
                        }

                        // Dispatch container tags
                        if (containerStep.Tags.Count > 0)
                        {
                            DispatchTags(containerStep.Tags, containerStep.LineNumber);
                        }

                        bool?[]? guards = null;
                        PendingEvaluation? pendingOptions = null;
                        if (ConditionMode == UnknownConditionMode.AskHost)
                        {
                            guards = new bool?[containerStep.Items.Count];
                            for (int i = 0; i < guards.Length; i++)
                            {
                                var item = containerStep.Items[i];
                                guards[i] = ResolveGuard(item.GuardCondition, item.LineNumber);
                                if (!guards[i].HasValue)
                                {
                                    pendingOptions ??= new PendingEvaluation(this);
                                    pendingOptions.Add(item.GuardExpressionSource ?? item.GuardCondition!,
                                        item.LineNumber, item.GuardColumn);
                                }
                            }
                            if (pendingOptions != null) yield return pendingOptions;
                        }
                        var choicePayload = BuildChoicePayload(containerStep, guards, pendingOptions?.Answers);

                        // If zero selectable options, smoothly skip over container!
                        if (choicePayload.SelectableCount == 0)
                        {
                            if (containerStep.IsLoop && _activeLoops.Count > 0 && _activeLoops.Peek().Loop.TargetNode == containerStep)
                            {
                                var (_, _, loopBoundaryDepth) = _activeLoops.Pop();
                                while (CallStack.Count > loopBoundaryDepth)
                                {
                                    CallStack.Pop();
                                }
                            }
                            continue;
                        }

                        CurrentPresentationId = ++_presentationCounter;
                        choicePayload.PresentationId = CurrentPresentationId;
                        CurrentChoice = choicePayload;
                        Status = ExecutionStatus.AwaitingChoice;
                        PublishContent();
                        yield break;
                    }

                    case ControlFlowStep cfStep:
                    {
                        ExecuteControlFlow(cfStep, null);
                        if (Status == ExecutionStatus.Completed)
                        {
                            yield break;
                        }
                        continue;
                    }
                }
            }
        }

        private bool ProcessBeatStep(StepNode step, bool resumeTrackWait = false)
        {
            if (!resumeTrackWait && TryWaitForClock(step)) return true;
            if (!resumeTrackWait) Trace(ExecutionTraceKind.Node, step.GetType().Name, step.LineNumber);
            int nextTag = DispatchBeatTags(step, resumeTrackWait ? _lane.PendingTagIndex : 0);
            if (Status == ExecutionStatus.WaitingForTrack)
            {
                _lane.PendingTrackStep = step;
                _lane.PendingTagIndex = nextTag;
                return true;
            }
            _lane.PendingTrackStep = null;
            _lane.PendingTagIndex = 0;
            if (IsImmediateControlDirective(step))
            {
                Status = ExecutionStatus.Ready;
                CurrentPresentationId = 0;
                return false;
            }
            CurrentPresentationId = ++_presentationCounter;
            CurrentPayload = CreateBeatPayload(step, CurrentPresentationId, ActiveAutoPolicy);
            Status = ExecutionStatus.SuspendedAtBeat;
            PublishContent();
            if (!_lane.IsMain)
            {
                Status = ExecutionStatus.Ready;
                CurrentPresentationId = 0;
                CurrentPayload = null;
                _readyLanes.Enqueue(_lane);
                return true;
            }
            return true;
        }

        private TextPayload CreateBeatPayload(StepNode step, long presentationId, AutoPolicy? policy, bool reportFallback = true)
        {
            var payload = new TextPayload
            {
                PresentationId = presentationId,
                LineNumber = step.LineNumber,
                Tags = step.Tags,
                AutoPolicy = policy
            };
            if (step is TextStep text) RefreshTextPayload(text, payload, reportFallback);
            else if (step is DirectiveStep directive)
            {
                payload.StepType = StepType.Directive;
                payload.Content = directive.Name;
                payload.ActualLanguage = RequestedLanguage;
                payload.RequestedLanguage = RequestedLanguage;
            }
            return payload;
        }

        private static bool IsImmediateControlDirective(StepNode step)
        {
            if (!(step is DirectiveStep directive) || !string.IsNullOrEmpty(directive.Name)) return false;
            bool control = false;
            foreach (var tag in step.Tags)
            {
                if (IsClockOperationTag(tag) || TrackOperation.IsTrackOperationTag(tag)) control = true;
                else if (!string.Equals(tag.Name, BuiltinTags.At, StringComparison.OrdinalIgnoreCase) &&
                    !string.Equals(tag.Name, BuiltinTags.Loop, StringComparison.OrdinalIgnoreCase)) return false;
            }
            return control;
        }

        private void EnsureLoopContext(StepNode node)
        {
            if (_activeLoops.Count > 0 && _activeLoops.Peek().Loop.TargetNode == node)
            {
                // Increment iteration
                _activeLoops.Peek().Loop.IterationCount++;
                return;
            }

            // Create new loop context
            var loop = new LoopContext(node);
            var resumeFrame = new CallFrame(_currentBlock, _currentStepIndex, _currentSteps, loopStackDepth: _activeLoops.Count)
            {
                SavedAutoPolicy = ActiveAutoPolicy
            };
            int callStackDepth = CallStack.Count;
            _activeLoops.Push((loop, resumeFrame, callStackDepth));
        }

        private void ApplyBreak()
        {
            if (_activeLoops.Count == 0)
            {
                throw new KtoryControlFlowException("No active loop container to break from.");
            }

            var (_, resumeFrame, loopBoundaryDepth) = _activeLoops.Pop();

            // Unwind call stack up to the loop boundary depth so that inline branch frames
            // created inside the loop are purged without disrupting outer call frames.
            while (CallStack.Count > loopBoundaryDepth)
            {
                CallStack.Pop();
            }

            _currentBlock = resumeFrame.Block;
            _currentSteps = resumeFrame.Steps;
            _currentStepIndex = resumeFrame.StepIndex;
            ActiveAutoPolicy = resumeFrame.SavedAutoPolicy;
            CurrentChoice = null;
            CurrentPayload = null;
        }

        private void ExecuteControlFlow(ControlFlowStep cf, ContainerStep? sourceContainer)
        {
            var kind = cf.FlowType == ControlFlowType.Call ? ExecutionTraceKind.Call
                : cf.FlowType == ControlFlowType.Return ? ExecutionTraceKind.Return
                : cf.FlowType == ControlFlowType.End ? ExecutionTraceKind.End : ExecutionTraceKind.Jump;
            Trace(kind, cf.ToString(), cf.LineNumber > 0 ? cf.LineNumber : CurrentLineNumber);
            switch (cf.FlowType)
            {
                case ControlFlowType.Jump:
                {
                    CallStack.Clear();
                    _activeLoops.Clear();
                    ActiveAutoPolicy = null;
                    if (!File.TryGetBlock(cf.TargetLabel!, out var targetBlock))
                    {
                        throw new KtoryException($"Jump target block '=== {cf.TargetLabel} ===' not found.");
                    }
                    _currentBlock = targetBlock;
                    _currentSteps = targetBlock.Steps;
                    _currentStepIndex = 0;
                    break;
                }

                case ControlFlowType.Call:
                {
                    if (!File.TryGetBlock(cf.TargetLabel!, out var targetBlock))
                    {
                        throw new KtoryException($"Call target block '=== {cf.TargetLabel} ===' not found.");
                    }

                    bool returnToContainer = sourceContainer?.IsLoop == true;
                    var returnFrame = new CallFrame(_currentBlock, _currentStepIndex, _currentSteps, CallFrameType.SectionCall, _activeLoops.Count)
                    {
                        SourceContainer = sourceContainer,
                        ReturnToContainer = returnToContainer,
                        SavedAutoPolicy = ActiveAutoPolicy
                    };
                    CallStack.Push(returnFrame);

                    // AUTO policy does not inherit into external subroutines per Specification §2.7
                    ActiveAutoPolicy = null;

                    _currentBlock = targetBlock;
                    _currentSteps = targetBlock.Steps;
                    _currentStepIndex = 0;
                    break;
                }

                case ControlFlowType.Return:
                {
                    // Unwind frames until we find a SectionCall frame (pierces inline branch blocks)
                    CallFrame? callFrame = null;
                    while (CallStack.Count > 0)
                    {
                        var f = CallStack.Pop();
                        if (f.FrameType == CallFrameType.SectionCall)
                        {
                            callFrame = f;
                            break;
                        }
                    }

                    if (callFrame == null)
                    {
                        throw new KtoryControlFlowException("-> return encountered with empty call stack.");
                    }

                    // Clean up any loops created within the returned subroutine,
                    // preserving loops that existed before entering the subroutine.
                    while (_activeLoops.Count > callFrame.LoopStackDepth)
                    {
                        _activeLoops.Pop();
                    }

                    _currentBlock = callFrame.Block;
                    _currentSteps = callFrame.Steps;
                    _currentStepIndex = callFrame.StepIndex;
                    ActiveAutoPolicy = callFrame.SavedAutoPolicy;

                    if (callFrame.ReturnToContainer && callFrame.SourceContainer != null)
                    {
                        _currentStepIndex--;
                        if (_currentStepIndex < 0) _currentStepIndex = 0;
                    }
                    break;
                }

                case ControlFlowType.Break:
                {
                    ApplyBreak();
                    break;
                }

                case ControlFlowType.End:
                {
                    CallStack.Clear();
                    _activeLoops.Clear();
                    ActiveAutoPolicy = null;
                    if (_lane.IsMain && !_currentBlock.IsRoot)
                    {
                        if (ResumeRootSectionAfter(_currentBlock))
                        {
                            return;
                        }
                    }
                    Status = ExecutionStatus.Completed;
                    break;
                }
            }
        }

        private ChoicePayload BuildChoicePayload(ContainerStep container, bool?[]? guards, bool[]? answers)
        {
            var options = new List<ChoiceOption>();
            int answerIndex = 0;

            for (int i = 0; i < container.Items.Count; i++)
            {
                var item = container.Items[i];
                bool isConsumed = VisitedItemIds.Contains(item.Id);
                bool conditionPass = guards == null
                    ? ResolveGuard(item.GuardCondition, item.LineNumber)!.Value
                    : guards[i] ?? answers![answerIndex++];

                bool canSelect = conditionPass && (!item.IsOneTime || !isConsumed);
                options.Add(CreateChoiceOption(item, isConsumed, canSelect));
            }

            return CreateChoicePayload(container, options);
        }

        private ChoiceOption CreateChoiceOption(ContainerItem item, bool isConsumed, bool canSelect, bool reportFallback = true)
        {
            var option = new ChoiceOption
            {
                Id = item.Id,
                LineNumber = item.LineNumber,
                Marker = item.Marker,
                IsConsumed = isConsumed,
                CanSelect = canSelect,
                Tags = item.Tags
            };
            RefreshChoiceOptionLanguage(item, option, reportFallback);
            return option;
        }

        private static ChoicePayload CreateChoicePayload(ContainerStep container, IReadOnlyList<ChoiceOption> options) =>
            new ChoicePayload
            {
                ContainerName = container.Name, LineNumber = container.LineNumber, IsLoop = container.IsLoop,
                Tags = container.Tags, Options = options
            };

        private bool ResumeRootSectionAfter(KtoryBlock block)
        {
            _currentBlock = File.RootBlock;
            _currentSteps = File.RootBlock.Steps;

            int maxLine = block.StartLineNumber;
            if (block.EndLineNumber > maxLine)
            {
                maxLine = block.EndLineNumber;
            }
            foreach (var s in block.Steps)
            {
                if (s.LineNumber > maxLine)
                {
                    maxLine = s.LineNumber;
                }
            }

            int resumeIndex = _currentSteps.FindIndex(s => s.LineNumber > maxLine);
            if (resumeIndex >= 0)
            {
                _currentStepIndex = resumeIndex;
                return true;
            }

            return false;
        }

        private void ClearActiveLoopsForBlock(KtoryBlock block)
        {
            while (_activeLoops.Count > 0 && _activeLoops.Peek().ResumeFrame.Block == block)
            {
                _activeLoops.Pop();
            }
        }
    }
}
