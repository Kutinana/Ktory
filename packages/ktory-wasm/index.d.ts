// With no source, each entry loads the packaged WASM beside its ES module.
export type WasmSource = string | URL | ArrayBuffer | ArrayBufferView;
export type KtoryErrorCode = 'WASM_LOAD' | 'WASM_RUNTIME' | 'INVALID_ARGUMENT' | 'SESSION' | 'DISPOSED';
export class KtoryError extends Error {
  readonly code: KtoryErrorCode;
  constructor(code: KtoryErrorCode, message: string, options?: { cause?: unknown });
}
/** 0 asks the host (package default), 1 accepts unknown conditions, 2 rejects them. */
export type ConditionMode = 0 | 1 | 2;
export interface SourceEdit {
  line: number;
  column: number;
  endLine: number;
  endColumn: number;
  replacement: string;
  notice?: string;
}
export interface Diagnostic {
  severity: 1 | 2 | 3 | 4;
  code: string;
  message: string;
  line: number;
  column: number;
  endLine: number;
  endColumn: number;
  fix?: SourceEdit;
}
export type TagScalar = string | number | boolean;
/** Configuration data, never an executable tag. Only the outer tag can contain these. */
export interface ParameterizedValue {
  name: string;
  positionalArgs: TagScalar[];
  namedArgs: Record<string, TagScalar>;
}
export type TagValue = TagScalar | ParameterizedValue;
export interface Tag {
  name: string;
  positionalArgs: TagValue[];
  namedArgs: Record<string, TagValue>;
  /** Resolved in the source file of portraitEnter. The default is data only. */
  speakerExpression?: string;
  speakerPortrait?: Pick<Tag, 'name' | 'positionalArgs' | 'namedArgs' | 'duplicate'>;
  duplicate?: string;
}
export type TextSegment =
  | { kind: 'text'; content: string; isLiteral: boolean }
  | ({ kind: 'tag' } & Tag)
  | { kind: 'endTag'; name: string };
export interface LocalizedValue {
  content: string;
  segments: TextSegment[] | null;
  requestedLanguage: string | null;
  actualLanguage: string | null;
}
export interface LocalizedText {
  primary: LocalizedValue;
  secondary: LocalizedValue | null;
}
export interface AutoPolicy {
  enabled: boolean;
  useEstimatedReadingTime: boolean;
  defaultWaitSeconds: number;
}
export interface Beat {
  stepId: string;
  presentationId: number;
  stepType: 0 | 1;
  speakerId: string | null;
  speakerActualLanguage: string | null;
  actualLanguage: string | null;
  requestedLanguage: string | null;
  autoPolicy: AutoPolicy | null;
  isAuto: boolean;
  isNarration: boolean;
  lineNumber: number;
  filePath?: string;
  content: string;
  speaker: string | null;
  text: LocalizedText;
  speakerName: LocalizedText | null;
  tags: Tag[];
}
export interface Choice {
  presentationId: number;
  tags: Tag[];
  selectableCount: number;
  lineNumber: number;
  filePath?: string;
  containerName: string;
  isLoop: boolean;
  options: {
    id: string;
    label: string;
    text: LocalizedText;
    canSelect: boolean;
    isConsumed: boolean;
    marker: string;
    actualLanguage: string | null;
    requestedLanguage: string | null;
    tags: Tag[];
    lineNumber: number;
    filePath?: string;
  }[];
}
export interface PresentationToken {
  sessionId: string;
  presentationId: number;
}
export type PresentationPhase = 'idle' | 'printing' | 'holding' | 'completed';
export interface PresentationTiming {
  phase: PresentationPhase;
  /** Whether a click can reveal the full text or advance the beat. */
  canClick: boolean;
  /** Seconds until fast-forward unlocks. Infinity means locked until printing finishes. */
  fastForwardLockRemaining: number;
  minimumHoldRemaining: number;
  autoAdvance: boolean;
  autoAdvanceRemaining: number;
  autoAdvanceSource: 'none' | 'directive' | 'autoRegion' | 'next';
  usesEstimatedWait: boolean;
}
export interface PresentationEvent {
  kind: 'fastForward' | 'hide';
  token: PresentationToken;
  laneId: string;
}
interface Presentation {
  payload: Beat | null;
  choice: Choice | null;
}
export interface LanePresentation extends Presentation {
  laneId: string;
  laneName: string;
  isMain: boolean;
  token: PresentationToken;
  status: 0 | 1 | 2 | 3 | 4 | 7 | 8 | 9;
  autoPolicy: AutoPolicy | null;
  requiresInput: boolean;
  timing: PresentationTiming | null;
}
export interface StoryOutput extends Presentation {
  /** Content, language refresh, track end, session end, snapshot restore. */
  kind: 0 | 1 | 2 | 3 | 4;
  sequence: number;
  sessionId: string;
  trackId: string;
  trackName: string | null;
  isMain: boolean;
  token: PresentationToken;
  languageChange: 0 | 1 | 2;
}
export interface SessionState extends PresentationToken, Presentation {
  status: 'Ready' | 'SuspendedAtBeat' | 'AwaitingChoice' | 'Completed' | 'Error'
    | 'WaitingForClock' | 'WaitingForTrack' | 'WaitingForEvaluation';
  activePresentations: LanePresentation[];
  retainedPresentations: LanePresentation[];
  outputEvents: StoryOutput[];
  /** Ordered content, standalone tag dispatches and clock resets for this reply.
   * Indices address outputEvents / clockResetRequests. Histories are not events. */
  deliveryEvents: (
    | { outputIndex: number; tags: Tag[] }
    /** A group before the output, associated with the same beat. */
    | { contextIndex: number; tags: Tag[] }
    | { lineNumber: number; isMain: boolean; tags: Tag[] }
    | { clockResetIndex: number }
  )[];
  timing: PresentationTiming | null;
  presentationEvents: PresentationEvent[];
  /** Whether a visible output still has a .duration pending, including after story completion. */
  hasPendingDisplayLifetime: boolean;
  autoPolicy: AutoPolicy | null;
  requestedLanguage: string | null;
  secondaryLanguage: string | null;
  defaultLanguage: string | null;
  visitedItems: string[];
  callStackDepth: number;
  recentLaneTags: {
    sessionId: string; laneId: string; laneName: string; isMain: boolean;
    lineNumber: number; filePath?: string; tags: Tag[]; currentPayload: Beat | null;
  }[];
  clocks: {
    clockId: number; name: string | null; sourceName: string | null; ownerLaneId: string;
    isExternal: boolean; position: number | null; declaredAtElapsedSeconds: number; lineNumber: number;
  }[];
  clockResetRequests: { sessionId: string; sourceName: string; clockId: number; lineNumber: number }[];
  recentTags: Tag[];
  diagnostics: { kind: 256 | 512; block: string; lineNumber: number; filePath?: string; message: string; laneId: string; laneName: string }[];
  pendingClockGates: {
    laneId: string; laneName: string; token: PresentationToken; clockName: string | null; clockId: number;
    sourceName: string | null; clockPosition: number | null; position: number; lineNumber: number;
  }[];
  evaluationRequests: { requestId: number; sessionId: string; expression: string; lineNumber: number; columnNumber: number }[];
  snapshot: string | null;
  scriptChanged: boolean | null;
}
export type DeepReadonly<T> =
  T extends readonly (infer U)[] ? readonly DeepReadonly<U>[] :
  T extends object ? { readonly [K in keyof T]: DeepReadonly<T[K]> } :
  T;
/**
 * State view returned when a session is created with `{ frozenViews: true }`.
 *
 * Cached delta fields (`payload`, `choice`, `autoPolicy`, `clocks`, `pendingClockGates`,
 * `evaluationRequests`), rolling histories (`recentTags`, `recentLaneTags`, `diagnostics`),
 * `visitedItems`, and `activePresentations` / `retainedPresentations` (including their nested
 * objects and arrays such as `text.primary.segments`, `tags`, `options`, `token`, and lane
 * `timing`) are deeply frozen and reused across unchanged turns.
 *
 * Per-turn event and timing fields (`outputEvents`, `deliveryEvents`, `clockResetRequests`,
 * `presentationEvents`, `timing`) are freshly created for each reply.
 */
export type FrozenSessionState = Omit<
  SessionState,
  | 'payload'
  | 'choice'
  | 'activePresentations'
  | 'retainedPresentations'
  | 'autoPolicy'
  | 'visitedItems'
  | 'recentLaneTags'
  | 'clocks'
  | 'recentTags'
  | 'diagnostics'
  | 'pendingClockGates'
  | 'evaluationRequests'
> & {
  readonly payload: DeepReadonly<Beat> | null;
  readonly choice: DeepReadonly<Choice> | null;
  readonly activePresentations: readonly DeepReadonly<LanePresentation>[];
  readonly retainedPresentations: readonly DeepReadonly<LanePresentation>[];
  readonly autoPolicy: DeepReadonly<AutoPolicy> | null;
  readonly visitedItems: readonly string[];
  readonly recentLaneTags: DeepReadonly<SessionState['recentLaneTags']>;
  readonly clocks: DeepReadonly<SessionState['clocks']>;
  readonly recentTags: DeepReadonly<SessionState['recentTags']>;
  readonly diagnostics: DeepReadonly<SessionState['diagnostics']>;
  readonly pendingClockGates: DeepReadonly<SessionState['pendingClockGates']>;
  readonly evaluationRequests: DeepReadonly<SessionState['evaluationRequests']>;
};
export interface SessionOptions {
  /**
   * When `true`, cached state fields and rolling histories are deeply frozen and reused across
   * unchanged turns instead of deep-copied per turn. Defaults to `false` (mutable, isolated
   * snapshots).
   */
  frozenViews?: boolean;
}
// Input before a successful start returns an empty object.
type Turn<State = SessionState> = Promise<State | { [K in keyof State]?: never }>;
type Token = [expectedPresentationId?: number | null, expectedSessionId?: string | null];
export type ClockPositions = Record<string, number | null>;
type TimedInput = [...Token, deltaTime?: number, sourcePositions?: ClockPositions];
export interface KtorySession<State = SessionState> {
  /** Available in the full runtime. Omit entryPath to use @entry or main.ktr. */
  startProject?(files: Record<string, string> | ReadonlyMap<string, string>, entryPath?: string | null,
    requestedLocale?: string | null, entryBlock?: string | null,
    secondaryLocale?: string | null, conditionMode?: ConditionMode): Promise<State>;
  start(script: string, requestedLocale?: string | null, entryBlock?: string | null,
    secondaryLocale?: string | null, conditionMode?: ConditionMode): Promise<State>;
  step(...input: TimedInput): Turn<State>;
  choice(choiceId: string, ...input: TimedInput): Turn<State>;
  break(...input: TimedInput): Turn<State>;
  printed(presentationId: number, sessionId: string): Turn<State>;
  click(presentationId: number, sessionId: string): Turn<State>;
  requestAdvance(presentationId: number, sessionId: string): Turn<State>;
  tick(deltaSeconds: number, sessionId: string, sourcePositions?: ClockPositions): Turn<State>;
  setLanguage(locale: string | null, ...token: Token): Turn<State>;
  setSecondaryLanguage(locale: string | null, ...token: Token): Turn<State>;
  advanceClocks(deltaTime: number, sessionId: string, sourcePositions?: ClockPositions): Turn<State>;
  reportClockPosition(sourceName: string, position: number, sessionId: string,
    deltaTime?: number, sourcePositions?: ClockPositions): Turn<State>;
  provideEvaluations(expectedSessionId: string, answers?: Record<number, boolean> | null): Promise<State>;
  exportSnapshot(): Promise<State & { snapshot: string }>;
  /** Available with modules that support incremental observations. */
  releaseOutput?(presentationId: number, sessionId: string): Turn<State>;
  observe?(): Turn<State>;
  refreshDialogue?(script: string): Promise<State | null>;
  restoreSnapshot(snapshot: string): Promise<State & { scriptChanged: boolean }>;
  lint(script: string): Promise<Diagnostic[]>;
  dispose(): void;
}
export interface TagDeclarations {
  tags: Record<string, {
    summary?: string;
    openArgs?: boolean;
    params?: {
      name: string;
      type?: 'any' | 'string' | 'number' | 'boolean' | 'parameterized';
      required?: boolean;
      positional?: boolean;
      summary?: string;
    }[];
  }>;
}
export interface KtoryLintUpdate {
  diagnostics: Diagnostic[];
  incremental: boolean;
}
export interface KtoryLintSession {
  reset(script: string, files?: string | Record<string, string | null> | null): KtoryLintUpdate;
  editLine(line: number, text: string): KtoryLintUpdate;
  dispose(): void;
}
export interface TagParameterMetadata {
  name: string;
  type: 'any' | 'string' | 'number' | 'boolean' | 'parameterized';
  required: boolean;
  positional: boolean;
  summary: string | null;
}
export interface TagMetadata {
  name: string;
  builtin: boolean;
  summary: string | null;
  openArgs: boolean;
  params: TagParameterMetadata[];
}
export interface ProjectSpeakerMetadata {
  id: string | null;
  aliases: string[];
  names: Record<string, string>;
  filePath: string;
  line: number;
  inherited: boolean;
}
export interface SectionReferenceMetadata {
  filePath: string;
  line: number;
  column: number;
  endColumn: number;
  name: string;
  targetFilePath: string;
  targetSection: string;
  kind: 'declaration' | 'jump' | 'call' | 'track';
}
export interface SpeakerReferenceMetadata {
  filePath: string;
  line: number;
  column: number;
  endColumn: number;
  alias: string;
  speakerId: string | null;
  declarationFilePath: string | null;
  declarationLine: number;
  isDeclaration: boolean;
}
export interface KtoryRuntime {
  inspectProject?(files: Record<string, string> | ReadonlyMap<string, string>, currentPath: string): {
    tagCheckDisabled: boolean;
    titles: Record<string, string>;
    files: { filePath: string; sections: { name: string; startLine: number; endLine: number }[] }[];
    diagnostics: (Diagnostic & { filePath?: string | null })[];
    definitions: { line: number; target: string; filePath: string; targetLine: number }[];
    speakers: ProjectSpeakerMetadata[];
    sectionReferences: SectionReferenceMetadata[];
    speakerReferences: SpeakerReferenceMetadata[];
    /** Tags written in this file with a named argument or a parameterized value. */
    parameterizedTags: (Tag & {line: number; column: number; endLine: number; endColumn: number})[];
  };
  inspectDeclarations?(files?: string | Record<string, string | null> | null): {
    builtins: TagMetadata[];
    tags: TagMetadata[];
  };
  /** Creates a session that returns deeply frozen, reused views for unchanged fields. */
  createSession(options: { frozenViews: true }): KtorySession<FrozenSessionState>;
  /** Creates a session that returns mutable, isolated snapshots per turn (default). */
  createSession(options?: { frozenViews?: false }): KtorySession<SessionState>;
  createSession(options?: SessionOptions): KtorySession<SessionState | FrozenSessionState>;
  createLintSession?(): KtoryLintSession;
  lint(script: string): Diagnostic[];
  lintWithDeclarations(script: string, declarations: string | TagDeclarations | null): {
    scriptDiagnostics: Diagnostic[]; declarationErrors: Diagnostic[];
  };
  lintWithProjectDeclarations(script: string, files: string | Record<string, string | null> | null): {
    scriptDiagnostics: Diagnostic[]; declarationDiagnostics: { path: string; diagnostic: Diagnostic }[];
  };
}
export function createKtoryWasm(source?: WasmSource): Promise<KtoryRuntime>;
