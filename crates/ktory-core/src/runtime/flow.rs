use crate::ast::{
    eq_ci, get_ci, BlockId, FlowType, ItemId, Script, SectionIndex, StepId, StepKind, TagId,
    TagValue,
};
use crate::dotnet::with_ordinal_ignore_case_key;
use crate::DiagnosticAction;

use super::conditions::{evaluation_branches, ConditionExpression, UnknownConditionMode};
use super::{
    ChoicePayload, ExecutionStatus, LaneId, RuntimeAutoPolicy, RuntimeError, Sequencer, TraceKind,
    TurnResult, ROOT,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallFrameType {
    SectionCall,
    InlineBranch,
    ConditionalBranch,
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

pub(super) struct FlowTargets {
    sections: SectionIndex,
    transfers: Vec<Option<BlockId>>,
    tracks: Vec<Option<BlockId>>,
    root_resumes: Vec<Option<usize>>,
    #[cfg(feature = "snapshots")]
    pub(super) has_conditions: bool,
}

impl FlowTargets {
    pub(super) fn new(script: &Script) -> Self {
        Self::with_sections(script, SectionIndex::new(script))
    }

    pub(super) fn with_sections(script: &Script, sections: SectionIndex) -> Self {
        #[cfg(feature = "snapshots")]
        let mut has_conditions = false;
        let transfers = script
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| match &step.kind {
                StepKind::Flow {
                    flow_type: FlowType::Jump | FlowType::Call,
                    target_label,
                } => {
                    let name = target_label.as_deref().unwrap_or_default();
                    match script.project_layout() {
                        Some(project) => {
                            project.target(project.step_path(StepId(index as u32)), name)
                        }
                        None => sections.find(name),
                    }
                }
                #[cfg(feature = "snapshots")]
                StepKind::Conditional { .. } => {
                    has_conditions = true;
                    None
                }
                _ => None,
            })
            .collect();
        let tracks = script
            .tags
            .iter()
            .enumerate()
            .map(|(index, tag)| match get_ci(&tag.named_args, "source") {
                Some(TagValue::String(source)) if eq_ci(&tag.name, "track") => {
                    match script.project_layout() {
                        Some(project) => project.track_target(TagId(index as u32), source),
                        None => sections.find(source),
                    }
                }
                _ => None,
            })
            .collect();
        Self {
            sections,
            transfers,
            tracks,
            root_resumes: Self::root_resumes(script),
            #[cfg(feature = "snapshots")]
            has_conditions,
        }
    }

    /// A Main section resumes at the first root step whose source line is
    /// strictly after the section. Bind that edge alongside explicit jumps.
    pub(super) fn root_resumes(script: &Script) -> Vec<Option<usize>> {
        if let Some(project) = script.project_layout() {
            return script
                .blocks
                .iter()
                .enumerate()
                .map(|(index, block)| {
                    if block.is_root {
                        return None;
                    }
                    let root = project.root(BlockId(index as u32));
                    let end = block
                        .steps
                        .iter()
                        .map(|id| script[*id].line_number)
                        .fold(block.start_line_number.max(block.end_line_number), u32::max);
                    script[root]
                        .steps
                        .iter()
                        .position(|id| script[*id].line_number > end)
                })
                .collect();
        }
        if script.blocks.len() < 2 {
            return Vec::new();
        }
        let root = &script.blocks[0].steps;
        let last_root_line = root
            .iter()
            .map(|id| script[*id].line_number)
            .max()
            .unwrap_or(0);
        if script.blocks[1..]
            .iter()
            .all(|b| b.start_line_number.max(b.end_line_number) >= last_root_line)
        {
            return Vec::new();
        }
        // The public AST may list root steps out of source order. Only prefix
        // maxima can ever be the first step past a given line.
        let mut maxima = Vec::with_capacity(root.len());
        let mut highest = 0;
        for (index, &id) in root.iter().enumerate() {
            let line = script[id].line_number;
            if line > highest {
                maxima.push((line, index));
                highest = line;
            }
        }
        let mut resumes = Vec::with_capacity(script.blocks.len());
        resumes.push(None);
        for block in &script.blocks[1..] {
            let boundary = block.start_line_number.max(block.end_line_number);
            let next = if boundary < last_root_line {
                let end = block
                    .steps
                    .iter()
                    .map(|id| script[*id].line_number)
                    .fold(boundary, u32::max);
                maxima
                    .get(maxima.partition_point(|&(line, _)| line <= end))
                    .map(|&(_, index)| index)
            } else {
                None
            };
            resumes.push(next);
        }
        resumes
    }

    pub(super) fn find_block(&self, label: &str) -> Option<BlockId> {
        self.sections.find(label)
    }

    pub(super) fn track_source(&self, tag: TagId) -> Option<BlockId> {
        self.tracks[tag.0 as usize]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum StepList {
    Block(BlockId),
    Branch(ItemId),
    ConditionalBranch(StepId, usize),
    #[cfg(feature = "snapshots")]
    ChoiceConditions(StepId),
}

impl StepList {
    pub(super) fn steps(self, script: &Script) -> &[StepId] {
        match self {
            Self::Block(block) => &script[block].steps,
            Self::Branch(item) => &script[item].inline_steps,
            Self::ConditionalBranch(step, branch) => {
                &script[step].conditional_branches()[branch].steps
            }
            #[cfg(feature = "snapshots")]
            Self::ChoiceConditions(step) => script[step].container_conditions(),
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
pub(super) struct AdvanceBudget {
    pub(super) instructions: i64,
    pub(super) recent_path: [Option<(BlockId, StepId)>; 10],
    pub(super) next_path_index: usize,
}

impl AdvanceBudget {
    fn record_step(&mut self, block: BlockId, step: StepId) {
        self.recent_path[self.next_path_index] = Some((block, step));
        self.next_path_index = (self.next_path_index + 1) % self.recent_path.len();
    }

    fn describe_path(&self, script: &Script) -> String {
        let (wrapped, earliest) = self.recent_path.split_at(self.next_path_index);
        earliest
            .iter()
            .chain(wrapped)
            .flatten()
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
            StepKind::Conditional { .. } => "#if".into(),
            StepKind::Text { .. } => format!("text:L{line}"),
        };
        format!("{}:L{line}({description})", script[block].label)
    }
}

pub(super) struct AdvanceContinuation {
    pub(super) budget: AdvanceBudget,
    pub(super) step: StepId,
    pub(super) values: Vec<Option<bool>>,
}

impl Sequencer {
    /// Number of pending returns on Main, excluding all auxiliary playheads.
    pub fn call_stack_depth(&self) -> usize {
        self[ROOT].flow.calls.len()
    }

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
        let line = node.line_number;
        let target = node.target_jump;
        let has_branch = !node.inline_steps.is_empty();
        if self.trace_enabled {
            self.trace(
                lane,
                turn,
                TraceKind::Choice,
                format!("{}: {}", node.id, option.label()),
                Some(line),
            );
        }
        if one_time {
            self.visit_item(node.id.clone());
        }
        let tags = &self.script[item].tags;
        if !tags.is_empty() {
            self.dispatch_tags(lane, turn, tags, line);
        }
        self.clear_lane_choice(lane);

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
        self.clear_lane_payload(lane);
        self.clear_lane_choice(lane);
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
            budget,
            step,
            mut values,
        } = continuation;
        let mut answers = answers.iter().copied();
        for value in &mut values {
            if value.is_none() {
                *value = answers.next();
            }
        }
        if self.apply_condition_values(lane, step, &values, turn) {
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
            budget.record_step(flow.block, step);
            self[lane].flow.step = Some(step);
            self[lane].flow.index += 1;
            self.set_lane_auto_policy(lane, policy);

            // Auxiliary playheads skip the menu and all its nested conditions.
            if skipped_container {
                continue;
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
            self.discard_lane_loop(lane);
            return None;
        }
        self[lane].flow.step = Some(step);
        let policy = self.lexical_auto_policy(self.script[step].lexical_auto_policy);
        self.set_lane_auto_policy(lane, policy);
        Some(step)
    }

    fn finish_step_list(&mut self, lane: LaneId, turn: &mut TurnResult) -> bool {
        if let Some(frame) = self[lane]
            .flow
            .calls
            .pop_if(|frame| frame.frame_type != CallFrameType::SectionCall)
        {
            if lane == ROOT {
                self.bump_call_stack_depth();
            }
            if frame.frame_type == CallFrameType::InlineBranch {
                self.trace(
                    lane,
                    turn,
                    TraceKind::Return,
                    "Inline branch completed",
                    None,
                );
            }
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
        self.clear_lane_stacks(lane);
        self.set_lane_auto_policy(lane, None);
        let block = self[lane].flow.block;
        if lane == ROOT && !self.script[block].is_root && self.resume_root_after(lane, block) {
            return false;
        }
        self[lane].status = ExecutionStatus::Completed;
        true
    }

    fn resume_root_after(&mut self, lane: LaneId, block: BlockId) -> bool {
        // Only explicit return unwinds a section call. Section end resumes by source position.
        let index = self
            .flow_targets
            .root_resumes
            .get(block.0 as usize)
            .copied()
            .flatten();
        let root = self
            .script
            .project_layout()
            .map_or(BlockId(0), |project| project.root(block));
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
                let tags = &self.script[step].tags;
                let line = self.script[step].line_number;
                if self.trace_enabled {
                    self.trace(lane, turn, TraceKind::Node, format!("#{name}"), None);
                }
                if !tags.is_empty() {
                    self.dispatch_tags(lane, turn, tags, line);
                }
                // The lexical policy was selected when the cursor entered this node.
                Ok(false)
            }
            StepKind::Text { .. } | StepKind::Directive { .. } => {
                self.enter_loop(lane, step);
                self.process_beat_step(lane, step, false, turn)
            }
            StepKind::Container { .. } => Ok(self.enter_container(lane, step, budget, turn)),
            StepKind::Conditional { .. } => Ok(self.enter_conditions(lane, step, budget, turn)),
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
        let StepKind::Container { name, .. } = &self.script[step].kind else {
            unreachable!()
        };
        if self.trace_enabled {
            self.trace(lane, turn, TraceKind::Node, format!("#{name}"), None);
        }
        if !self.enter_loop(lane, step) {
            self[lane].flow.discard_loop();
            return false;
        }
        let node = &self.script[step];
        let StepKind::Container {
            name, conditions, ..
        } = &node.kind
        else {
            unreachable!()
        };
        let line = node.line_number;
        if !eq_ci(name, "choice") {
            self.trace(lane, turn, TraceKind::Warning,
                format!("No handler for container '#{name}' at line {line}; falling back to choice behavior."), Some(line));
        }
        if !node.tags.is_empty() {
            self.dispatch_tags(lane, turn, &node.tags, line);
        }
        if conditions.is_empty() {
            self.publish_choice(lane, step, None, turn)
        } else {
            self.enter_conditions(lane, step, budget, turn)
        }
    }

    fn enter_conditions(
        &mut self,
        lane: LaneId,
        step: StepId,
        budget: &mut AdvanceBudget,
        turn: &mut TurnResult,
    ) -> bool {
        let branches = evaluation_branches(&self.script, step);
        let mut values = Vec::with_capacity(branches.len());
        let mut requests = Vec::new();
        for (group, index) in branches {
            let value = self.resolve_condition(group, index);
            if value.is_none() && self.condition_mode == UnknownConditionMode::AskHost {
                let branch = &self.script[group].conditional_branches()[index];
                requests.push(ConditionExpression {
                    expression: branch
                        .expression
                        .as_ref()
                        .expect("unknown condition")
                        .clone(),
                    line_number: branch.line_number,
                    column_number: branch.column_number,
                });
            }
            values.push(value);
        }
        if requests.is_empty() {
            return self.apply_condition_values(lane, step, &values, turn);
        }
        self.suspend_evaluation(
            lane,
            requests,
            AdvanceContinuation {
                budget: std::mem::take(budget),
                step,
                values,
            },
            turn,
        );
        true
    }

    fn apply_condition_values(
        &mut self,
        lane: LaneId,
        step: StepId,
        values: &[Option<bool>],
        turn: &mut TurnResult,
    ) -> bool {
        if let StepKind::Container {
            items, conditions, ..
        } = &self.script[step].kind
        {
            let mut passes = vec![true; items.len()];
            let mut values = values.iter().copied();
            for index in 0..conditions.len() {
                let group = self.script[step].container_conditions()[index];
                self.apply_choice_conditions(lane, group, true, &mut values, &mut passes, turn);
            }
            return self.publish_choice(lane, step, Some(&passes), turn);
        }

        for (index, value) in values.iter().enumerate() {
            match value {
                None => self.warn_unknown_condition(lane, step, index, turn),
                Some(false) => {}
                Some(true) => {
                    let branch = &self.script[step].conditional_branches()[index];
                    if !branch.tags.is_empty() {
                        self.dispatch_tags(lane, turn, &branch.tags, branch.line_number);
                    }
                    self.push_frame(lane, CallFrameType::ConditionalBranch, None);
                    self[lane].flow.steps = StepList::ConditionalBranch(step, index);
                    self[lane].flow.index = 0;
                    break;
                }
            }
        }
        false
    }

    fn apply_choice_conditions(
        &mut self,
        lane: LaneId,
        group: StepId,
        parent_selected: bool,
        values: &mut impl Iterator<Item = Option<bool>>,
        passes: &mut [bool],
        turn: &mut TurnResult,
    ) {
        let mut matched = false;
        for index in 0..self.script[group].conditional_branches().len() {
            let condition = values.next().expect("choice condition");
            let considered = parent_selected && !matched;
            if considered && condition.is_none() {
                self.warn_unknown_condition(lane, group, index, turn);
            }
            let selected = considered && condition == Some(true);
            matched |= selected;
            let branch = &self.script[group].conditional_branches()[index];
            if selected && !branch.tags.is_empty() {
                self.dispatch_tags(lane, turn, &branch.tags, branch.line_number);
            }
            if parent_selected && !selected {
                let (start, end) = branch.choice_range.expect("choice branch range");
                passes[start..end].fill(false);
            }
            for child_index in 0..branch.steps.len() {
                let child = self.script[group].conditional_branches()[index].steps[child_index];
                self.apply_choice_conditions(lane, child, selected, values, passes, turn);
            }
        }
    }

    fn publish_choice(
        &mut self,
        lane: LaneId,
        step: StepId,
        passes: Option<&[bool]>,
        turn: &mut TurnResult,
    ) -> bool {
        let node = &self.script[step];
        let StepKind::Container { items, .. } = &node.kind else {
            unreachable!()
        };
        let line_number = node.line_number;
        let is_loop = self.loop_limit(step).is_some();
        let mut options = Vec::with_capacity(items.len());
        let item_count = items.len();
        for index in 0..item_count {
            let item = self.script[step].container_items()[index];
            let node = &self.script[item];
            let is_consumed = self.is_visited(&node.id);
            let is_one_time = node.marker == '*';
            let passes = passes.is_none_or(|passes| passes[index]);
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
                self.discard_lane_loop(lane);
            }
            return false;
        }
        let presentation_id = self.next_presentation_id();
        self[lane].presentation_id = presentation_id;
        let StepKind::Container { name, .. } = &self.script[step].kind else {
            unreachable!()
        };
        self[lane].choice = Some(ChoicePayload {
            #[cfg(feature = "multi-file-projects")]
            file_path: self.script.step_file_path(step).map(str::to_owned),
            presentation_id,
            line_number,
            container_name: name.clone(),
            is_loop,
            tags: self.script[step].tags.clone(),
            options,
        });
        if lane == ROOT {
            self.bump_choice();
        }
        self[lane].status = ExecutionStatus::AwaitingChoice;
        self.publish_content(lane, turn);
        true
    }

    pub(super) fn is_visited(&self, id: &str) -> bool {
        if self.visited_item_keys.is_empty() {
            return false;
        }
        with_ordinal_ignore_case_key(id, |key| self.visited_item_keys.contains(key))
    }

    pub(super) fn loop_limit(&self, step: StepId) -> Option<i32> {
        self.beat_controls.loop_limit(step)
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

    fn clear_lane_stacks(&mut self, lane: LaneId) {
        let had_calls = lane == ROOT && !self[ROOT].flow.calls.is_empty();
        self[lane].flow.clear_stacks();
        if had_calls {
            self.bump_call_stack_depth();
        }
    }

    fn discard_lane_loop(&mut self, lane: LaneId) -> Option<ResumePosition> {
        let before = if lane == ROOT {
            self[ROOT].flow.calls.len()
        } else {
            0
        };
        let resume = self[lane].flow.discard_loop();
        if lane == ROOT && self[ROOT].flow.calls.len() != before {
            self.bump_call_stack_depth();
        }
        resume
    }

    fn apply_break(&mut self, lane: LaneId) -> Result<(), RuntimeError> {
        let Some(resume) = self.discard_lane_loop(lane) else {
            return Err(RuntimeError::control_flow(
                "No active loop container to break from.",
            ));
        };
        self[lane].flow.restore(resume, false);
        self.set_lane_auto_policy(lane, resume.auto_policy);
        self.clear_lane_choice(lane);
        self.clear_lane_payload(lane);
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
        if lane == ROOT {
            self.bump_call_stack_depth();
        }
    }

    fn restore_frame(&mut self, lane: LaneId, frame: CallFrame) {
        let flow = &mut self[lane].flow;
        flow.loops.truncate(frame.loop_depth);
        flow.restore(frame.resume, frame.return_to_container);
        self.set_lane_auto_policy(lane, frame.resume.auto_policy);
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
        if self.trace_enabled {
            let target = target_label.as_deref().unwrap_or_default();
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
        }
        match flow_type {
            FlowType::Jump => {
                self.clear_lane_stacks(lane);
                self.set_lane_auto_policy(lane, None);
                let block = self.flow_targets.transfers[step.0 as usize]
                    .ok_or_else(|| self.missing_transfer(step, DiagnosticAction::Jump, "Jump"))?;
                self[lane].flow.enter_block(block);
            }
            FlowType::Call => {
                let block = self.flow_targets.transfers[step.0 as usize]
                    .ok_or_else(|| self.missing_transfer(step, DiagnosticAction::Call, "Call"))?;
                self.push_frame(lane, CallFrameType::SectionCall, source_container);
                self.set_lane_auto_policy(lane, None);
                self[lane].flow.enter_block(block);
            }
            FlowType::Return => {
                while let Some(frame) = self[lane].flow.calls.pop() {
                    if lane == ROOT {
                        self.bump_call_stack_depth();
                    }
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

    fn missing_transfer(&self, step: StepId, action: DiagnosticAction, verb: &str) -> RuntimeError {
        let step = &self.script[step];
        let StepKind::Flow { target_label, .. } = &step.kind else {
            unreachable!();
        };
        let target = target_label.as_deref().unwrap_or_default();
        let error = RuntimeError::missing_section(
            format!("{verb} target block '=== {target} ===' not found."),
            target,
            action,
        );
        if step.line_number > 0 {
            error.with_location(step.line_number, step.source_column)
        } else {
            error
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn main_section_returns_use_the_first_eligible_root_step_in_execution_order() {
        let mut script =
            crate::parse(": before\n=== Section ===\n  : section\n: first\n: equal\n: last")
                .unwrap();
        let section = script.find_block("Section").unwrap();
        let steps = script[BlockId(0)].steps.clone();
        // Deliberately nonmonotonic, with a root line equal to the highest
        // section step. Tools can assemble such a Script before starting it.
        for (id, line) in steps.iter().zip([1, 90, 40, 100]) {
            script[*id].line_number = line;
        }
        let inner = script[section].steps[0];
        script[inner].line_number = 40;
        let mut session = Sequencer::new(script);
        session.start(Some("Section"), None, None).unwrap();
        let turn = session.step(None).unwrap();
        assert_eq!(turn.outputs[0].payload.as_ref().unwrap().content(), "first");
        let turn = session.step(None).unwrap();
        assert_eq!(turn.outputs[0].payload.as_ref().unwrap().content(), "equal");
    }

    #[test]
    fn session_binds_targets_from_the_current_ast() {
        let mut script = crate::parse("-> Old\n=== Old ===\n  : line\n").unwrap();
        let root_jump = script[BlockId(0)].steps[0];
        let section = script.find_block("old").unwrap();
        script[section].label = "Été".into();
        let StepKind::Flow { target_label, .. } = &mut script[root_jump].kind else {
            panic!("expected the root jump");
        };
        *target_label = Some("été".into());
        assert!(script.find_block("old").is_none());

        let mut session = Sequencer::new(script);
        let turn = session.start(None, None, None).unwrap();
        assert_eq!(session.current_block_label(), "Été");
        assert_eq!(turn.outputs.len(), 1);
    }

    #[test]
    fn source_session_keeps_fingerprint_and_binds_unicode_targets() {
        let source = "-> été\r\n=== ÉTÉ ===\r\n  : hello\r\n";
        let mut session = Sequencer::from_source(source).unwrap();
        assert_eq!(
            session.script().source_fingerprint,
            crate::parse(source).unwrap().source_fingerprint
        );
        let turn = session.start(None, None, None).unwrap();
        assert_eq!(session.current_block_label(), "ÉTÉ");
        assert_eq!(turn.outputs.len(), 1);
    }

    #[cfg(feature = "snapshots")]
    #[test]
    fn restored_choice_history_preserves_ordinal_matching_and_restart_clears_it() {
        let source = "#choice\n  * [Take]\n    : first\n  * [Leave]\n    : second\n";
        let mut script = crate::parse(source).unwrap();
        script.items[0].id = "𐐨".into();
        let mut session = Sequencer::new(script);
        session.start(None, None, None).unwrap();
        session.submit_choice("𐐀", None).unwrap();
        assert_eq!(session.visited_item_ids(), ["𐐨"]);
        let snapshot = session.export_snapshot().unwrap();
        session.invalidate_session().unwrap();
        assert!(!session.is_visited("𐐀"));
        session.restore_snapshot(&snapshot).unwrap();
        assert!(session.is_visited("𐐀"));
        assert_eq!(session.visited_item_ids(), ["𐐨"]);
        session.start(None, None, None).unwrap();
        assert!(!session.is_visited("𐐀"));
        assert!(session.current_choice().unwrap().options[0].can_select);
    }
}
