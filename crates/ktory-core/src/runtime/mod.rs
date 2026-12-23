//! Deterministic story sessions driven by plain inputs and ordered turn deliveries.

mod clocks;
mod conditions;
mod flow;
mod input;
mod language;
mod output;
mod presentation;
mod saved_text;
mod scheduler;
#[cfg(feature = "snapshots")]
mod snapshot;
#[cfg(feature = "snapshots")]
mod snapshot_fingerprint;
#[cfg(feature = "snapshots")]
mod snapshot_json;
#[cfg(feature = "snapshots")]
mod snapshot_script;

pub use clocks::{ClockSnapshot, LaneClockGate};
pub use conditions::{EvaluationRequest, UnknownConditionMode};
pub use flow::{CallFrameInfo, CallFrameType, LoopInfo};
pub use language::{
    AutoPolicyData, ChoiceOption, ChoicePayload, LanguageRefreshChange, LocalizedTextOutput,
    ResolvedLocalizedValue, ResolvedTextSegment, StepType, TextPayload,
};
pub use output::{
    ClockResetRequest, ExecutionTrace, LanePresentation, LanePresentationMetadata, LaneTagDispatch,
    StoryOutput, StoryOutputKind, TraceKind, TurnDelivery, TurnDeliveryKind, TurnResult,
};
#[cfg(feature = "snapshots")]
pub use snapshot::SnapshotRestoreResult;

pub use presentation::{
    AutoAdvanceSource, DisplayLifetimeController, MultiTrackPresentationController,
    PresentationController, PresentationDelivery, PresentationDeliveryKind, PresentationError,
    PresentationOperationResult, PresentationPhase, PresentationResult,
};

use self::clocks::{ClockId, Clocks, PendingClockGate};
use self::conditions::{Conditions, PendingEvaluation};
use self::flow::{FlowTargets, LaneFlow};
use self::language::{LanguageState, RuntimeAutoPolicy};
use self::output::RetainedOutput;
use self::saved_text::SavedText;
use self::scheduler::BeatControls;
#[cfg(feature = "snapshots")]
use self::snapshot_script::SnapshotMetadata;
use crate::ast::{BlockId, Script, SectionIndex, StepId, StepKind, SyntaxError};
use crate::dotnet::ordinal_ignore_case_key;
use crate::{DiagnosticAction, DiagnosticCode, DiagnosticParams};
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fmt;
use std::ops::{Index, IndexMut};

pub(crate) fn section_root_resumes(script: &Script) -> Vec<Option<usize>> {
    FlowTargets::root_resumes(script)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecutionStatus {
    Ready,
    SuspendedAtBeat,
    AwaitingChoice,
    Completed,
    Error,
    WaitingForClock,
    WaitingForTrack,
    WaitingForEvaluation,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresentationToken {
    /// An unbound controller starts with no session ID. An invalidated session has an empty ID.
    pub session_id: Option<String>,
    pub presentation_id: i64,
}

impl PresentationToken {
    pub fn session_id(&self) -> &str {
        self.session_id.as_deref().unwrap_or_default()
    }
}

impl fmt::Display for PresentationToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.session_id(), self.presentation_id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuntimeErrorKind {
    Execution,
    ControlFlow,
    InstructionBudget,
    Argument,
    Snapshot,
}

#[derive(Debug)]
pub struct RuntimeError {
    pub kind: RuntimeErrorKind,
    pub message: String,
    pub line: Option<u32>,
    pub column: Option<u32>,
    pub argument: Option<String>,
    pub code: DiagnosticCode,
    pub params: Box<DiagnosticParams>,
}

impl RuntimeError {
    fn new(kind: RuntimeErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            line: None,
            column: None,
            argument: None,
            code: DiagnosticCode::RuntimeError,
            params: Box::default(),
        }
    }

    fn execution(message: impl Into<String>) -> Self {
        Self::new(RuntimeErrorKind::Execution, message)
    }

    fn missing_section(message: impl Into<String>, target: &str, action: DiagnosticAction) -> Self {
        let mut error = Self::execution(message);
        error.code = DiagnosticCode::MissingSection;
        error.params.target = Some(target.into());
        error.params.action = Some(action);
        error
    }

    fn control_flow(message: impl Into<String>) -> Self {
        Self::new(RuntimeErrorKind::ControlFlow, message)
    }

    #[cfg(feature = "snapshots")]
    fn snapshot(message: impl Into<String>) -> Self {
        Self::new(RuntimeErrorKind::Snapshot, message)
    }

    fn instruction_budget(message: impl Into<String>) -> Self {
        Self::new(RuntimeErrorKind::InstructionBudget, message)
    }

    fn argument(name: &str, message: impl Into<String>) -> Self {
        let message = message.into();
        let mut error = Self::new(
            RuntimeErrorKind::Argument,
            format!("{message} (Parameter '{name}')"),
        );
        error.argument = Some(name.into());
        error
    }

    fn with_location(mut self, line: u32, column: u32) -> Self {
        self.line = Some(line);
        self.column = Some(column);
        self.params.line = (line > 0).then_some(line);
        self.message = format!("{} (Line: {line}, Column: {column})", self.message);
        self
    }
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for RuntimeError {}

/// Deliveries produced before a runtime operation failed are still observable.
#[derive(Debug)]
pub struct OperationError {
    pub error: RuntimeError,
    pub turn: TurnResult,
}

impl fmt::Display for OperationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for OperationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

pub type OperationResult = Result<TurnResult, Box<OperationError>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct LaneId(usize);

const ROOT: LaneId = LaneId(0);

struct Lane {
    id: String,
    name: SavedText,
    flow: LaneFlow,
    status: ExecutionStatus,
    presentation_id: i64,
    payload: Option<TextPayload>,
    retained_slot: Option<usize>,
    choice: Option<ChoicePayload>,
    auto_policy: Option<RuntimeAutoPolicy>,
    fallback_warnings: BTreeSet<String>,
    default_clock: Option<ClockId>,
    clock_gate: Option<PendingClockGate>,
    pending_track: Option<LaneId>,
    pending_track_step: Option<StepId>,
    pending_tag_index: usize,
}

impl Lane {
    fn new(block: BlockId, id: String, name: SavedText) -> Self {
        Self {
            id,
            name,
            flow: LaneFlow::new(block),
            status: ExecutionStatus::Ready,
            presentation_id: 0,
            payload: None,
            retained_slot: None,
            choice: None,
            auto_policy: None,
            fallback_warnings: BTreeSet::new(),
            default_clock: None,
            clock_gate: None,
            pending_track: None,
            pending_track_step: None,
            pending_tag_index: 0,
        }
    }

    fn root() -> Self {
        Self::new(BlockId(0), "root".into(), "root".into())
    }
}

/// A parsed script with a section index guaranteed to match its AST.
/// Use this to prepare a source load before assigning a host session namespace.
pub struct PreparedScript {
    script: Script,
    sections: SectionIndex,
}

impl PreparedScript {
    pub fn parse(source: &str) -> Result<Self, SyntaxError> {
        let (script, sections) = crate::parser::parse_for_session(source)?;
        Ok(Self { script, sections })
    }

    pub fn into_sequencer(self, namespace: u64) -> Sequencer {
        let targets = FlowTargets::with_sections(&self.script, self.sections);
        Sequencer::with_flow_targets(self.script, targets, namespace)
    }
}

/// Monotonic per-domain mutation counters for incremental state projection.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DomainRevisions {
    pub root_presentation: u64,
    pub payload: u64,
    pub choice: u64,
    pub language: u64,
    pub pending_evaluations: u64,
    pub clocks: u64,
    pub pending_clock_gates: u64,
    pub call_stack_depth: u64,
    pub auto_policy: u64,
}

impl DomainRevisions {
    pub(super) fn bump_all(&mut self) {
        self.root_presentation = self.root_presentation.wrapping_add(1);
        self.payload = self.payload.wrapping_add(1);
        self.choice = self.choice.wrapping_add(1);
        self.language = self.language.wrapping_add(1);
        self.pending_evaluations = self.pending_evaluations.wrapping_add(1);
        self.clocks = self.clocks.wrapping_add(1);
        self.pending_clock_gates = self.pending_clock_gates.wrapping_add(1);
        self.call_stack_depth = self.call_stack_depth.wrapping_add(1);
        self.auto_policy = self.auto_policy.wrapping_add(1);
    }
}

pub struct Sequencer {
    script: Script,
    beat_controls: BeatControls,
    flow_targets: FlowTargets,
    #[cfg(feature = "snapshots")]
    snapshot_metadata: SnapshotMetadata,
    session_namespace: u64,
    session_counter: u64,
    session_id: String,
    presentation_counter: i64,
    output_sequence: i64,
    language: LanguageState,
    conditions: Conditions,
    pending_evaluation: Option<PendingEvaluation>,
    clocks: Clocks,
    visited_item_ids: Vec<String>,
    visited_item_keys: HashSet<String>,
    #[cfg(feature = "snapshots")]
    unpaired_visited_ids: HashMap<usize, SavedText>,
    #[cfg(feature = "snapshots")]
    unpaired_step_ids: HashMap<i64, SavedText>,
    lanes: Vec<Option<Lane>>,
    free_lanes: Vec<LaneId>,
    active_lanes: Vec<LaneId>,
    ready_lanes: VecDeque<LaneId>,
    named_tracks: Vec<(SavedText, Option<LaneId>)>,
    lane_counter: i64,
    session_ended: bool,
    operation_lane: LaneId,
    batch_instructions: i64,
    starting_session: bool,
    trace_enabled: bool,
    retained: Vec<Option<RetainedOutput>>,
    auxiliary_retained_slots: HashMap<i64, usize>,
    retained_updates: Option<Vec<usize>>,
    free_retained: Vec<usize>,
    released_main_output: Option<PresentationToken>,
    revisions: DomainRevisions,
    pub condition_mode: UnknownConditionMode,
    pub max_instruction_budget_per_advance: i32,
    pub max_instruction_budget_per_batch: i32,
    pub max_active_lanes: i32,
}

impl Index<LaneId> for Sequencer {
    type Output = Lane;

    fn index(&self, id: LaneId) -> &Self::Output {
        self.lanes[id.0].as_ref().expect("occupied lane slot")
    }
}

impl IndexMut<LaneId> for Sequencer {
    fn index_mut(&mut self, id: LaneId) -> &mut Self::Output {
        if id == ROOT {
            self.revisions.root_presentation = self.revisions.root_presentation.wrapping_add(1);
        }
        let lane = self.lanes[id.0].as_mut().expect("occupied lane slot");
        if let (Some(slots), Some(slot)) = (&mut self.retained_updates, lane.retained_slot) {
            if slots.last() != Some(&slot) {
                slots.push(slot);
            }
        }
        lane
    }
}

impl Sequencer {
    /// Creates a ready sequencer from a parsed script.
    pub fn new(script: Script) -> Self {
        Self::with_session_namespace(script, 0)
    }

    /// Parses text and reuses its validated section index for execution.
    pub fn from_source(source: &str) -> Result<Self, SyntaxError> {
        Ok(PreparedScript::parse(source)?.into_sequencer(0))
    }

    #[cfg(feature = "multi-file-projects")]
    pub fn from_project(
        bundle: &crate::ProjectBundle,
        entry_path: Option<&str>,
        entry_section: Option<&str>,
    ) -> Result<Self, SyntaxError> {
        Ok(Self::new(bundle.compile(entry_path, entry_section)?))
    }

    #[cfg(feature = "multi-file-projects")]
    pub fn start_project(
        bundle: &crate::ProjectBundle,
        entry_path: Option<&str>,
        entry_section: Option<&str>,
        primary: Option<&str>,
        secondary: Option<&str>,
    ) -> Result<(Self, OperationResult), SyntaxError> {
        let mut session = Self::from_project(bundle, entry_path, entry_section)?;
        let turn = session.start(None, primary, secondary);
        Ok((session, turn))
    }

    /// Hosts that replace sequencers while retaining old tokens can give each
    /// instance a distinct namespace to avoid reusing session identities.
    pub fn with_session_namespace(script: Script, namespace: u64) -> Self {
        let targets = FlowTargets::new(&script);
        Self::with_flow_targets(script, targets, namespace)
    }

    fn with_flow_targets(script: Script, flow_targets: FlowTargets, namespace: u64) -> Self {
        let language = LanguageState::new(&script);
        Self {
            beat_controls: BeatControls::new(&script),
            flow_targets,
            #[cfg(feature = "snapshots")]
            snapshot_metadata: SnapshotMetadata::default(),
            script,
            session_namespace: namespace,
            session_counter: 0,
            session_id: String::new(),
            presentation_counter: 0,
            output_sequence: 0,
            language,
            conditions: Conditions::default(),
            pending_evaluation: None,
            clocks: Clocks::default(),
            visited_item_ids: Vec::new(),
            visited_item_keys: HashSet::new(),
            #[cfg(feature = "snapshots")]
            unpaired_visited_ids: HashMap::new(),
            #[cfg(feature = "snapshots")]
            unpaired_step_ids: HashMap::new(),
            lanes: vec![Some(Lane::root())],
            free_lanes: Vec::new(),
            active_lanes: vec![ROOT],
            ready_lanes: VecDeque::new(),
            named_tracks: Vec::new(),
            lane_counter: 0,
            session_ended: false,
            operation_lane: ROOT,
            batch_instructions: 0,
            starting_session: false,
            trace_enabled: true,
            retained: Vec::new(),
            auxiliary_retained_slots: HashMap::new(),
            retained_updates: None,
            free_retained: Vec::new(),
            released_main_output: None,
            revisions: DomainRevisions::default(),
            condition_mode: UnknownConditionMode::AskHost,
            max_instruction_budget_per_advance: 10_000,
            max_instruction_budget_per_batch: 10_000,
            max_active_lanes: 128,
        }
    }

    pub fn script(&self) -> &Script {
        &self.script
    }

    pub fn domain_revisions(&self) -> DomainRevisions {
        self.revisions
    }

    fn bump_root_presentation(&mut self) {
        self.revisions.root_presentation = self.revisions.root_presentation.wrapping_add(1);
    }

    fn bump_payload(&mut self) {
        self.revisions.payload = self.revisions.payload.wrapping_add(1);
    }

    fn bump_choice(&mut self) {
        self.revisions.choice = self.revisions.choice.wrapping_add(1);
    }

    fn bump_language(&mut self) {
        self.revisions.language = self.revisions.language.wrapping_add(1);
    }

    fn bump_pending_evaluations(&mut self) {
        self.revisions.pending_evaluations = self.revisions.pending_evaluations.wrapping_add(1);
    }

    fn bump_clocks(&mut self) {
        self.revisions.clocks = self.revisions.clocks.wrapping_add(1);
    }

    fn bump_pending_clock_gates(&mut self) {
        self.revisions.pending_clock_gates = self.revisions.pending_clock_gates.wrapping_add(1);
    }

    fn bump_call_stack_depth(&mut self) {
        self.revisions.call_stack_depth = self.revisions.call_stack_depth.wrapping_add(1);
    }

    fn bump_auto_policy(&mut self) {
        self.revisions.auto_policy = self.revisions.auto_policy.wrapping_add(1);
    }

    fn clear_lane_choice(&mut self, lane: LaneId) {
        if self[lane].choice.take().is_some() && lane == ROOT {
            self.bump_choice();
        }
    }

    fn set_lane_auto_policy(&mut self, lane: LaneId, policy: Option<RuntimeAutoPolicy>) {
        let changed =
            lane == ROOT && self[ROOT].auto_policy.map(|p| p.data) != policy.map(|p| p.data);
        self[lane].auto_policy = policy;
        if changed {
            self.bump_auto_policy();
        }
    }

    pub fn status(&self) -> ExecutionStatus {
        if self.pending_evaluation.is_some() {
            ExecutionStatus::WaitingForEvaluation
        } else {
            self[ROOT].status
        }
    }

    pub fn current_session_id(&self) -> &str {
        &self.session_id
    }

    pub fn current_presentation_id(&self) -> i64 {
        self[ROOT].presentation_id
    }

    pub fn current_presentation_token(&self) -> PresentationToken {
        self.token_for(self.current_presentation_id())
    }

    pub fn current_block_label(&self) -> &str {
        &self.script[self[ROOT].flow.block].label
    }

    pub fn current_file_path(&self) -> Option<&str> {
        self.script.block_file_path(self[ROOT].flow.block)
    }

    fn find_section(&self, section: &str, file_path: Option<&str>) -> Option<BlockId> {
        match self.script.project_layout() {
            Some(project) => match file_path {
                Some(path) => project.find(path, section),
                None => project.target(project.entry_path(), section),
            },
            None if file_path.is_none() => self.flow_targets.find_block(section),
            None => None,
        }
    }

    pub fn current_line_number(&self) -> u32 {
        self.lane_line(ROOT)
    }

    pub fn current_node_type(&self) -> &'static str {
        match self[ROOT].flow.step.map(|id| &self.script[id].kind) {
            None => "none",
            Some(StepKind::Text { .. }) => "text",
            Some(StepKind::Directive { .. }) => "directive",
            Some(StepKind::Container { .. }) => "container",
            Some(StepKind::Conditional { .. }) => "conditional",
            Some(StepKind::Flow { .. }) => "controlFlow",
        }
    }

    pub fn current_payload(&self) -> Option<&TextPayload> {
        self[ROOT].payload.as_ref()
    }

    pub fn current_choice(&self) -> Option<&ChoicePayload> {
        self[ROOT].choice.as_ref()
    }

    pub fn active_auto_policy(&self) -> Option<AutoPolicyData> {
        self[ROOT].auto_policy.map(|policy| policy.data)
    }

    pub fn visited_item_ids(&self) -> &[String] {
        &self.visited_item_ids
    }

    fn clear_visited_items(&mut self) {
        self.visited_item_ids.clear();
        self.visited_item_keys.clear();
        #[cfg(feature = "snapshots")]
        self.unpaired_visited_ids.clear();
    }

    fn visit_item(&mut self, id: String) {
        if self.visited_item_keys.insert(ordinal_ignore_case_key(&id)) {
            self.visited_item_ids.push(id);
        }
    }

    #[cfg(feature = "snapshots")]
    fn restore_visited_items(&mut self, visited: Vec<SavedText>) {
        self.clear_visited_items();
        for id in visited {
            if id.is_unpaired() {
                let index = self.visited_item_ids.len();
                self.visited_item_ids.push(id.as_str().to_owned());
                self.unpaired_visited_ids.insert(index, id);
            } else {
                self.visit_item(id.into_string());
            }
        }
    }

    fn lane_line(&self, lane: LaneId) -> u32 {
        self[lane]
            .flow
            .step
            .map_or(0, |step| self.script[step].line_number)
    }

    fn token_for(&self, presentation_id: i64) -> PresentationToken {
        PresentationToken {
            session_id: Some(self.session_id.clone()),
            presentation_id,
        }
    }

    fn next_presentation_id(&mut self) -> i64 {
        // A restored counter can be near the unchecked C# Int64 boundary.
        self.presentation_counter = self.presentation_counter.wrapping_add(1);
        self.presentation_counter
    }

    fn clear_fallback_warnings(&mut self, lane: LaneId) {
        self[lane].fallback_warnings.clear();
    }
}
