use std::collections::VecDeque;

use crate::ast::{eq_ci, get_ci, BlockId, FlowType, ItemId, Script, StepId, StepKind};

use super::conditions::GuardExpression;
use super::{
    ChoicePayload, ExecutionStatus, LaneId, RuntimeAutoPolicy, RuntimeError, Sequencer, TraceKind,
    TurnResult, ROOT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallFrameType {
    SectionCall,
    InlineBranch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallFrameInfo {
    pub block: String,
    pub resume_line: u32,
    pub frame_type: CallFrameType,
    pub returns_to_container: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoopInfo {
    pub block: String,
    pub line_number: u32,
    pub iteration: i32,
    pub limit: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum StepList {
    Block(BlockId),
    Branch(ItemId),
}

impl StepList {
    pub(super) fn steps(self, script: &Script) -> &[StepId] {
        match self {
            Self::Block(block) => &script[block].steps,
            Self::Branch(item) => &script[item].inline_steps,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct ResumePosition {
    pub(super) block: BlockId,
    pub(super) steps: StepList,
    pub(super) index: usize,
    pub(super) auto_policy: Option<RuntimeAutoPolicy>,
}

pub(super) struct CallFrame {
    pub(super) resume: ResumePosition,
    pub(super) frame_type: CallFrameType,
    pub(super) loop_depth: usize,
    pub(super) source_container: Option<StepId>,
    pub(super) return_to_container: bool,
}

pub(super) struct ActiveLoop {
    pub(super) step: StepId,
    pub(super) iteration: i32,
    pub(super) limit: i32,
    pub(super) resume: CallFrame,
    pub(super) call_depth: usize,
}

impl ActiveLoop {
    fn next_iteration(&mut self) -> bool {
        self.iteration = self.iteration.wrapping_add(1);
        self.limit <= 0 || self.iteration <= self.limit
    }
}

pub(super) struct LaneFlow {
    pub(super) block: BlockId,
    pub(super) step: Option<StepId>,
    pub(super) steps: StepList,
    pub(super) index: usize,
    pub(super) calls: Vec<CallFrame>,
    pub(super) loops: Vec<ActiveLoop>,
}

impl LaneFlow {
    pub(super) fn new(block: BlockId) -> Self {
        Self {
            block,
            step: None,
            steps: StepList::Block(block),
            index: 0,
            calls: Vec::new(),
            loops: Vec::new(),
        }
    }

    pub(super) fn clear_stacks(&mut self) {
        self.calls.clear();
        self.loops.clear();
    }

    fn enter_block(&mut self, block: BlockId) {
        self.block = block;
        self.steps = StepList::Block(block);
        self.index = 0;
    }

    fn resume_position(&self, auto_policy: Option<RuntimeAutoPolicy>) -> ResumePosition {
        ResumePosition {
            block: self.block,
            steps: self.steps,
            index: self.index,
            auto_policy,
        }
    }

    fn restore(&mut self, position: ResumePosition, return_to_container: bool) {
        self.block = position.block;
        self.steps = position.steps;
        self.index = position
            .index
            .saturating_sub(usize::from(return_to_container));
    }

    fn discard_loop(&mut self) -> Option<ResumePosition> {
        let active_loop = self.loops.pop()?;
        self.calls.truncate(active_loop.call_depth);
        Some(active_loop.resume.resume)
    }
}

#[derive(Default)]
struct AdvanceBudget {
    instructions: i64,
    recent_path: VecDeque<(BlockId, StepId)>,
}

impl AdvanceBudget {
    fn record_step(&mut self, block: BlockId, step: StepId) {
        if self.recent_path.len() == 10 {
            self.recent_path.pop_front();
        }
        self.recent_path.push_back((block, step));
    }

    fn describe_path(&self, script: &Script) -> String {
        self.recent_path
            .iter()
            .map(|&(block, step)| Self::describe_step(script, block, step))
            .collect::<Vec<_>>()
            .join(" -> ")
    }

    fn describe_step(script: &Script, block: BlockId, step: StepId) -> String {
        let node = &script[step];
        let line = node.line_number;
        let description = match &node.kind {
            StepKind::Flow {
                flow_type,
                target_label,
            } => {
                let target = target_label.as_deref().unwrap_or_default();
                format!("{flow_type:?} {target}").trim().to_owned()
            }
            StepKind::Directive { name } => format!("#{name}"),
            StepKind::Container { name, .. } => format!("container:{name}"),
            StepKind::Text { .. } => format!("text:L{line}"),
        };
        format!("{}:L{line}({description})", script[block].label)
    }
}

pub(super) struct AdvanceContinuation {
    budget: AdvanceBudget,
    decision: EvaluationDecision,
}

enum EvaluationDecision {
    StepGuard(StepId),
    ChoiceGuards(StepId, Vec<Option<bool>>),
}

impl Sequencer {
    pub fn get_call_stack_snapshot(&self) -> Vec<CallFrameInfo> {
        self[ROOT]
            .flow
            .calls
            .iter()
            .rev()
            .map(|frame| {
                let resume_line = match frame.source_container.filter(|_| frame.return_to_container)
                {
                    Some(container) => self.script[container].line_number,
                    None => frame
                        .resume
                        .steps
                        .steps(&self.script)
                        .get(frame.resume.index)
                        .map_or(0, |step| self.script[*step].line_number),
                };
                CallFrameInfo {
                    block: self.script[frame.resume.block].label.clone(),
                    resume_line,
                    frame_type: frame.frame_type,
                    returns_to_container: frame.return_to_container,
                }
            })
            .collect()
    }

    pub fn get_active_loops_snapshot(&self) -> Vec<LoopInfo> {
        self[ROOT]
            .flow
            .loops
            .iter()
            .rev()
            .map(|active_loop| LoopInfo {
                block: self.script[active_loop.resume.resume.block].label.clone(),
                line_number: self.script[active_loop.step].line_number,
                iteration: active_loop.iteration,
                limit: active_loop.limit,
            })
            .collect()
    }

    pub(super) fn submit_choice_core(
        &mut self,
        lane: LaneId,
        identifier: &str,
        turn: &mut TurnResult,
    ) -> Result<(), RuntimeError> {
        let Some(choice) = self[lane]
            .choice
            .as_ref()
            .filter(|_| self[lane].status == ExecutionStatus::AwaitingChoice)
        else {
            return Err(RuntimeError::control_flow(
                "Not currently awaiting a choice submission.",
            ));
        };
        let container = self[lane]
            .flow
            .step
            .expect("an active choice has a current step");
        let StepKind::Container { items, .. } = &self.script[container].kind else {
            unreachable!("an active choice was built from a container");
        };
        let Some((&item, option)) = items.iter().zip(&choice.options).find(|(item, option)| {
            let label = option.label();
            eq_ci(&self.script[**item].id, identifier)
                || eq_ci(label, identifier)
                || identifier
                    .strip_prefix('[')
                    .and_then(|id| id.strip_suffix(']'))
                    .is_some_and(|id| eq_ci(label, id))
        }) else {
            return Err(RuntimeError::execution(format!(
                "Choice item '{identifier}' not found in container."
            )));
        };
        let node = &self.script[item];
        let one_time = node.marker == '*';
        if !option.can_select || (one_time && self.is_visited(&node.id)) {
            return Err(RuntimeError::control_flow(format!(
                "Choice item '{identifier}' is consumed or not selectable."
            )));
        }
        let id = node.id.clone();
        let message = format!("{id}: {}", option.label());
        let line = node.line_number;
        let tags = node.tags.clone();
        let target = node.target_jump;
        let has_branch = !node.inline_steps.is_empty();
        self.trace(lane, turn, TraceKind::Choice, message, Some(line));
        if one_time && !self.is_visited(&id) {
            self.visited_item_ids.push(id);
        }
        if !tags.is_empty() {
            self.dispatch_tags(lane, turn, &tags, line);
        }
        self[lane].choice = None;

        let is_loop = self.loop_limit(container).is_some();
        if let Some(target) = target {
            self.execute_control_flow(lane, target, Some(container), turn)?;
        } else if has_branch {
            self.push_frame(lane, CallFrameType::InlineBranch, Some(container));
            self[lane].flow.steps = StepList::Branch(item);
            self[lane].flow.index = 0;
        } else if is_loop {
            self[lane].flow.index -= 1;
        }
        self.advance(lane, turn)
    }

    pub(super) fn break_core(
        &mut self,
        lane: LaneId,
        turn: &mut TurnResult,
    ) -> Result<(), RuntimeError> {
        self.trace(lane, turn, TraceKind::Jump, "Host break", None);
        self.apply_break(lane)?;
        self.advance(lane, turn)
    }

    pub(super) fn advance(
        &mut self,
        lane: LaneId,
        turn: &mut TurnResult,
    ) -> Result<(), RuntimeError> {
        if self[lane].status == ExecutionStatus::Completed {
            return Ok(());
        }
        self[lane].payload = None;
        self[lane].choice = None;
        self[lane].presentation_id = 0;
        self.clear_fallback_warnings(lane);
        self.run_advance(lane, AdvanceBudget::default(), turn)
    }

    pub(super) fn resume_evaluation(
        &mut self,
        lane: LaneId,
        continuation: AdvanceContinuation,
        answers: &[bool],
        turn: &mut TurnResult,
    ) -> Result<(), RuntimeError> {
        let AdvanceContinuation {
            mut budget,
            decision,
        } = continuation;
        let yielded = match decision {
            EvaluationDecision::StepGuard(step) => {
                answers[0] && self.execute_step(lane, step, &mut budget, turn)?
            }
            EvaluationDecision::ChoiceGuards(step, mut guards) => {
                let mut answers = answers.iter();
                for guard in &mut guards {
                    if guard.is_none() {
                        *guard = answers.next().copied();
                    }
                }
                self.publish_choice(lane, step, Some(&guards), turn)
            }
        };
        if yielded {
            return Ok(());
        }
        self.run_advance(lane, budget, turn)
    }

    fn run_advance(
        &mut self,
        lane: LaneId,
        mut budget: AdvanceBudget,
        turn: &mut TurnResult,
    ) -> Result<(), RuntimeError> {
        loop {
            self.consume_instruction(lane, &mut budget)?;
            if let Some(step) = self.repeated_beat(lane) {
                if self.process_beat_step(lane, step, false, turn)? {
                    return Ok(());
                }
                continue;
            }

            let flow = &self[lane].flow;
            let Some(&step) = flow.steps.steps(&self.script).get(flow.index) else {
                if self.finish_step_list(lane, turn) {
                    return Ok(());
                }
                continue;
            };
            let node = &self.script[step];
            let policy = self.lexical_auto_policy(node.lexical_auto_policy);
            let skipped_container = lane != ROOT && matches!(node.kind, StepKind::Container { .. });
            let guard = node.guard_condition.clone();
            let line = node.line_number;
            let column = node.guard_column;
            budget.record_step(flow.block, step);
            self[lane].flow.step = Some(step);
            self[lane].flow.index += 1;
            self[lane].auto_policy = policy;

            // Auxiliary playheads skip a choice before any of its guards can pause the batch.
            if skipped_container {
                continue;
            }
            if let Some(expression) = guard.filter(|guard| !guard.is_empty()) {
                match self.resolve_guard(lane, Some(&expression), line, turn) {
                    Some(true) => {}
                    Some(false) => continue,
                    None => {
                        let source = self.script[step].guard_expression_source.clone();
                        self.suspend_evaluation(
                            lane,
                            vec![GuardExpression {
                                expression: source.unwrap_or(expression),
                                line_number: line,
                                column_number: column,
                            }],
                            AdvanceContinuation {
                                budget,
                                decision: EvaluationDecision::StepGuard(step),
                            },
                            turn,
                        );
                        return Ok(());
                    }
                }
            }
            if self.execute_step(lane, step, &mut budget, turn)? {
                return Ok(());
            }
        }
    }

    fn consume_instruction(
        &mut self,
        lane: LaneId,
        budget: &mut AdvanceBudget,
    ) -> Result<(), RuntimeError> {
        self.batch_instructions += 1;
        budget.instructions += 1;
        let exceeded = if self.batch_instructions > i64::from(self.max_instruction_budget_per_batch)
        {
            Some((self.max_instruction_budget_per_batch, "batch"))
        } else if budget.instructions > i64::from(self.max_instruction_budget_per_advance) {
            Some((self.max_instruction_budget_per_advance, "single advance"))
        } else {
            None
        };
        let Some((limit, phase)) = exceeded else {
            return Ok(());
        };
        self[lane].status = ExecutionStatus::Error;
        let flow = &self[lane].flow;
        let block = &self.script[flow.block].label;
        let index = flow.index;
        let line = flow.step.map_or_else(String::new, |step| {
            self.script[step].line_number.to_string()
        });
        let trail = budget.describe_path(&self.script);
        Err(RuntimeError::instruction_budget(format!(
            "Instruction budget of {limit} exceeded during {phase}. Possible infinite loop detected in script.\n\
             Last active block: '{block}', step index: {index}, line: {line}.\n\
             Recent execution path: {trail}"
        )))
    }

    fn repeated_beat(&mut self, lane: LaneId) -> Option<StepId> {
        let step = self[lane].flow.loops.last()?.step;
        if matches!(self.script[step].kind, StepKind::Container { .. }) {
            return None;
        }
        if !self[lane].flow.loops.last_mut()?.next_iteration() {
            self[lane].flow.discard_loop();
            return None;
        }
        self[lane].flow.step = Some(step);
        self[lane].auto_policy = self.lexical_auto_policy(self.script[step].lexical_auto_policy);
        Some(step)
    }

    fn finish_step_list(&mut self, lane: LaneId, turn: &mut TurnResult) -> bool {
        if let Some(frame) = self[lane]
            .flow
            .calls
            .pop_if(|frame| frame.frame_type == CallFrameType::InlineBranch)
        {
            self.trace(
                lane,
                turn,
                TraceKind::Return,
                "Inline branch completed",
                None,
            );
            self.restore_frame(lane, frame);
            return false;
        }
        let block = self[lane].flow.block;
        let message = if lane != ROOT {
            "Lane completed"
        } else if self.script[block].is_root {
            "Root completed"
        } else {
            "Section completed; resume root"
        };
        self.trace(lane, turn, TraceKind::End, message, None);
        self.complete_or_resume_root(lane)
    }

    fn complete_or_resume_root(&mut self, lane: LaneId) -> bool {
        self[lane].flow.clear_stacks();
        self[lane].auto_policy = None;
        let block = self[lane].flow.block;
        if lane == ROOT && !self.script[block].is_root && self.resume_root_after(lane, block) {
            return false;
        }
        self[lane].status = ExecutionStatus::Completed;
        true
    }

    fn resume_root_after(&mut self, lane: LaneId, block: BlockId) -> bool {
        // Only explicit return unwinds a section call. Section end resumes by source position.
        let block = &self.script[block];
        let max_line = block
            .steps
            .iter()
            .map(|step| self.script[*step].line_number)
            .fold(block.start_line_number.max(block.end_line_number), u32::max);
        let root = BlockId(0);
        let index = self.script[root]
            .steps
            .iter()
            .position(|step| self.script[*step].line_number > max_line);
        self[lane].flow.block = root;
        self[lane].flow.steps = StepList::Block(root);
        if let Some(index) = index {
            self[lane].flow.index = index;
        }
        index.is_some()
    }

    fn execute_step(
        &mut self,
        lane: LaneId,
        step: StepId,
        budget: &mut AdvanceBudget,
        turn: &mut TurnResult,
    ) -> Result<bool, RuntimeError> {
        match &self.script[step].kind {
            StepKind::Directive { name } if eq_ci(name, "AUTO") || eq_ci(name, "AUTO_END") => {
                let message = format!("#{name}");
                let tags = self.script[step].tags.clone();
                let line = self.script[step].line_number;
                self.trace(lane, turn, TraceKind::Node, message, None);
                if !tags.is_empty() {
                    self.dispatch_tags(lane, turn, &tags, line);
                }
                // The lexical policy was selected when the cursor entered this node.
                Ok(false)
            }
            StepKind::Text { .. } | StepKind::Directive { .. } => {
                self.enter_loop(lane, step);
                self.process_beat_step(lane, step, false, turn)
            }
            StepKind::Container { .. } => Ok(self.enter_container(lane, step, budget, turn)),
            StepKind::Flow { .. } => {
                self.execute_control_flow(lane, step, None, turn)?;
                Ok(self[lane].status == ExecutionStatus::Completed)
            }
        }
    }

    fn enter_container(
        &mut self,
        lane: LaneId,
        step: StepId,
        budget: &mut AdvanceBudget,
        turn: &mut TurnResult,
    ) -> bool {
        let node = &self.script[step];
        let StepKind::Container { name, items } = &node.kind else {
            unreachable!()
        };
        let name = name.clone();
        let tags = node.tags.clone();
        let line = node.line_number;
        let items = items.clone();
        self.trace(lane, turn, TraceKind::Node, format!("#{name}"), None);
        if !self.enter_loop(lane, step) {
            self[lane].flow.discard_loop();
            return false;
        }
        if !eq_ci(&name, "choice") {
            self.trace(lane, turn, TraceKind::Warning,
                format!("No handler for container '#{name}' at line {line}; falling back to choice behavior."), Some(line));
        }
        if !tags.is_empty() {
            self.dispatch_tags(lane, turn, &tags, line);
        }
        if self.condition_mode != super::UnknownConditionMode::AskHost {
            return self.publish_choice(lane, step, None, turn);
        }

        let mut guards = Vec::with_capacity(items.len());
        let mut requests = Vec::new();
        for item in items {
            let node = &self.script[item];
            let condition = node.guard_condition.clone();
            let source = node.guard_expression_source.clone();
            let line_number = node.line_number;
            let column_number = node.guard_column;
            let value = self.resolve_guard(lane, condition.as_deref(), line_number, turn);
            if value.is_none() {
                requests.push(GuardExpression {
                    expression: source
                        .or(condition)
                        .expect("an unknown guard has an expression"),
                    line_number,
                    column_number,
                });
            }
            guards.push(value);
        }
        if requests.is_empty() {
            return self.publish_choice(lane, step, Some(&guards), turn);
        }
        self.suspend_evaluation(
            lane,
            requests,
            AdvanceContinuation {
                budget: std::mem::take(budget),
                decision: EvaluationDecision::ChoiceGuards(step, guards),
            },
            turn,
        );
        true
    }

    fn publish_choice(
        &mut self,
        lane: LaneId,
        step: StepId,
        guards: Option<&[Option<bool>]>,
        turn: &mut TurnResult,
    ) -> bool {
        let node = &self.script[step];
        let StepKind::Container { name, items } = &node.kind else {
            unreachable!()
        };
        let line_number = node.line_number;
        let container_name = name.clone();
        let tags = node.tags.clone();
        let is_loop = self.loop_limit(step).is_some();
        let mut options = Vec::with_capacity(items.len());
        for (index, item) in items.clone().into_iter().enumerate() {
            let node = &self.script[item];
            let is_consumed = self.is_visited(&node.id);
            let is_one_time = node.marker == '*';
            let passes = if let Some(guards) = guards {
                guards[index].expect("all deferred guards have been answered")
            } else {
                let condition = node.guard_condition.clone();
                let line = node.line_number;
                self.resolve_guard(lane, condition.as_deref(), line, turn)
                    .expect("an implicit condition mode produces a bool")
            };
            options.push(self.create_choice_option(
                lane,
                item,
                is_consumed,
                passes && (!is_one_time || !is_consumed),
                turn,
            ));
        }
        if !options.iter().any(|option| option.can_select) {
            if is_loop
                && self[lane]
                    .flow
                    .loops
                    .last()
                    .is_some_and(|active_loop| active_loop.step == step)
            {
                self[lane].flow.discard_loop();
            }
            return false;
        }
        let presentation_id = self.next_presentation_id();
        self[lane].presentation_id = presentation_id;
        self[lane].choice = Some(ChoicePayload {
            presentation_id,
            line_number,
            container_name,
            is_loop,
            tags,
            options,
        });
        self[lane].status = ExecutionStatus::AwaitingChoice;
        self.publish_content(lane, turn);
        true
    }

    pub(super) fn is_visited(&self, id: &str) -> bool {
        self.visited_item_ids
            .iter()
            .enumerate()
            .any(|(i, visited)| !self.unpaired_visited_ids.contains_key(&i) && eq_ci(visited, id))
    }

    pub(super) fn loop_limit(&self, step: StepId) -> Option<i32> {
        let tag = self.script[step]
            .tags
            .iter()
            .map(|&tag| &self.script[tag])
            .find(|tag| eq_ci(&tag.name, "loop"))?;
        Some(
            get_ci(&tag.named_args, "count")
                .map_or(-1, |count| (count.number().unwrap_or(1.0) as i32).max(1)),
        )
    }

    fn enter_loop(&mut self, lane: LaneId, step: StepId) -> bool {
        let Some(limit) = self.loop_limit(step) else {
            return true;
        };
        let policy = self[lane].auto_policy;
        let flow = &mut self[lane].flow;
        if let Some(active_loop) = flow
            .loops
            .last_mut()
            .filter(|active_loop| active_loop.step == step)
        {
            return active_loop.next_iteration();
        }
        flow.loops.push(ActiveLoop {
            step,
            iteration: 1,
            limit,
            resume: CallFrame {
                resume: flow.resume_position(policy),
                frame_type: CallFrameType::SectionCall,
                loop_depth: flow.loops.len(),
                source_container: None,
                return_to_container: false,
            },
            call_depth: flow.calls.len(),
        });
        true
    }

    fn apply_break(&mut self, lane: LaneId) -> Result<(), RuntimeError> {
        let Some(resume) = self[lane].flow.discard_loop() else {
            return Err(RuntimeError::control_flow(
                "No active loop container to break from.",
            ));
        };
        self[lane].flow.restore(resume, false);
        self[lane].auto_policy = resume.auto_policy;
        self[lane].choice = None;
        self[lane].payload = None;
        Ok(())
    }

    fn push_frame(
        &mut self,
        lane: LaneId,
        frame_type: CallFrameType,
        source_container: Option<StepId>,
    ) {
        let return_to_container =
            source_container.is_some_and(|step| self.loop_limit(step).is_some());
        let policy = self[lane].auto_policy;
        let flow = &mut self[lane].flow;
        flow.calls.push(CallFrame {
            resume: flow.resume_position(policy),
            frame_type,
            loop_depth: flow.loops.len(),
            source_container,
            return_to_container,
        });
    }

    fn restore_frame(&mut self, lane: LaneId, frame: CallFrame) {
        let flow = &mut self[lane].flow;
        flow.loops.truncate(frame.loop_depth);
        flow.restore(frame.resume, frame.return_to_container);
        self[lane].auto_policy = frame.resume.auto_policy;
    }

    fn execute_control_flow(
        &mut self,
        lane: LaneId,
        step: StepId,
        source_container: Option<StepId>,
        turn: &mut TurnResult,
    ) -> Result<(), RuntimeError> {
        let node = &self.script[step];
        let StepKind::Flow {
            flow_type,
            target_label,
        } = &node.kind
        else {
            unreachable!()
        };
        let flow_type = *flow_type;
        let target = target_label.clone().unwrap_or_default();
        let (kind, message) = match flow_type {
            FlowType::Jump => (TraceKind::Jump, format!("-> {target}")),
            FlowType::Call => (TraceKind::Call, format!("=> {target}")),
            FlowType::Return => (TraceKind::Return, "-> return".into()),
            FlowType::Break => (TraceKind::Jump, "-> break".into()),
            FlowType::End => (TraceKind::End, "-> end".into()),
        };
        self.trace(
            lane,
            turn,
            kind,
            message,
            (node.line_number > 0).then_some(node.line_number),
        );
        match flow_type {
            FlowType::Jump => {
                self[lane].flow.clear_stacks();
                self[lane].auto_policy = None;
                let block = self.script.find_block(&target).ok_or_else(|| {
                    RuntimeError::execution(format!(
                        "Jump target block '=== {target} ===' not found."
                    ))
                })?;
                self[lane].flow.enter_block(block);
            }
            FlowType::Call => {
                let block = self.script.find_block(&target).ok_or_else(|| {
                    RuntimeError::execution(format!(
                        "Call target block '=== {target} ===' not found."
                    ))
                })?;
                self.push_frame(lane, CallFrameType::SectionCall, source_container);
                self[lane].auto_policy = None;
                self[lane].flow.enter_block(block);
            }
            FlowType::Return => {
                while let Some(frame) = self[lane].flow.calls.pop() {
                    if frame.frame_type == CallFrameType::SectionCall {
                        self.restore_frame(lane, frame);
                        return Ok(());
                    }
                }
                return Err(RuntimeError::control_flow(
                    "-> return encountered with empty call stack.",
                ));
            }
            FlowType::Break => self.apply_break(lane)?,
            FlowType::End => {
                self.complete_or_resume_root(lane);
            }
        }
        Ok(())
    }
}
