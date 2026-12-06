// Pass bytes in Node or a URL in the browser. The default is the sibling ktory_wasm.wasm.
export type WasmSource = string | URL | BufferSource;
export interface Diagnostic {
  severity: number;
  code: string;
  message: string;
  line: number;
  column: number;
  endLine: number;
  endColumn: number;
}
export interface Tag {
  name: string;
  positionalArgs: (string | number | boolean)[];
  namedArgs: Record<string, string | number | boolean>;
}
export interface LocalizedValue {
  content: string;
  segments: { content: string; isLiteral: boolean }[] | null;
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
  stepType: number;
  speakerId: string | null;
  speakerActualLanguage: string | null;
  actualLanguage: string | null;
  requestedLanguage: string | null;
  autoPolicy: AutoPolicy | null;
  isAuto: boolean;
  isNarration: boolean;
  lineNumber: number;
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
  }[];
}
export interface PresentationToken {
  sessionId: string;
  presentationId: number;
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
  status: number;
  autoPolicy: AutoPolicy | null;
  requiresInput: boolean;
}
export interface StoryOutput extends Presentation {
  kind: number;
  sequence: number;
  sessionId: string;
  trackId: string;
  trackName: string | null;
  isMain: boolean;
  token: PresentationToken;
  languageChange: number;
}
export interface SessionState extends PresentationToken, Presentation {
  status: 'Ready' | 'SuspendedAtBeat' | 'AwaitingChoice' | 'Completed' | 'Error'
    | 'WaitingForClock' | 'WaitingForTrack' | 'WaitingForEvaluation';
  activePresentations: LanePresentation[];
  retainedPresentations: LanePresentation[];
  outputEvents: StoryOutput[];
  autoPolicy: AutoPolicy | null;
  requestedLanguage: string;
  secondaryLanguage: string | null;
  defaultLanguage: string | null;
  visitedItems: string[];
  callStackDepth: number;
  recentLaneTags: {
    sessionId: string; laneId: string; laneName: string; isMain: boolean;
    lineNumber: number; tags: Tag[]; currentPayload: Beat | null;
  }[];
  clocks: {
    clockId: number; name: string | null; sourceName: string | null; ownerLaneId: string;
    isExternal: boolean; position: number | null; declaredAtElapsedSeconds: number; lineNumber: number;
  }[];
  clockResetRequests: { sessionId: string; sourceName: string; clockId: number; lineNumber: number }[];
  recentTags: Tag[];
  diagnostics: { kind: number; block: string; lineNumber: number; message: string; laneId: string; laneName: string }[];
  pendingClockGates: {
    laneId: string; laneName: string; token: PresentationToken; clockName: string | null; clockId: number;
    sourceName: string | null; clockPosition: number | null; position: number; lineNumber: number;
  }[];
  evaluationRequests: { requestId: number; sessionId: string; expression: string; lineNumber: number; columnNumber: number }[];
  snapshot: string | null;
  scriptChanged: boolean | null;
}
// Input before a successful start returns an empty object.
type Turn = Promise<SessionState | { [K in keyof SessionState]?: never }>;
type Token = [expectedPresentationId?: number | null, expectedSessionId?: string | null];
type Positions = Record<string, number | null>;
type TimedInput = [...Token, deltaTime?: number, sourcePositions?: Positions];
export interface KtorySession {
  start(script: string, requestedLocale?: string | null, entryBlock?: string | null,
    secondaryLocale?: string | null, conditionMode?: 0 | 1 | 2): Promise<SessionState>;
  step(...input: TimedInput): Turn;
  choice(choiceId: string, ...input: TimedInput): Turn;
  break(...input: TimedInput): Turn;
  setLanguage(locale: string | null, ...token: Token): Turn;
  setSecondaryLanguage(locale: string | null, ...token: Token): Turn;
  advanceClocks(deltaTime: number, sessionId: string, sourcePositions?: Positions): Turn;
  reportClockPosition(sourceName: string, position: number, sessionId: string,
    deltaTime?: number, sourcePositions?: Positions): Turn;
  provideEvaluations(expectedSessionId: string, answers?: Record<number, boolean> | null): Promise<SessionState>;
  exportSnapshot(): Promise<SessionState & { snapshot: string }>;
  restoreSnapshot(snapshot: string): Promise<SessionState & { scriptChanged: boolean }>;
  lint(script: string): Promise<Diagnostic[]>;
  dispose(): void;
}
export interface KtoryRuntime {
  createSession(): KtorySession;
  lint(script: string): Diagnostic[];
  lintWithDeclarations(script: string, declarations: string | object | null): {
    scriptDiagnostics: Diagnostic[]; declarationErrors: Diagnostic[];
  };
  lintWithProjectDeclarations(script: string, files: string | Record<string, string | null> | null): {
    scriptDiagnostics: Diagnostic[]; declarationDiagnostics: { path: string; diagnostic: Diagnostic }[];
  };
}
export function createKtoryWasm(source?: WasmSource): Promise<KtoryRuntime>;
export function createReaderWasm(source?: WasmSource, samplesUrl?: string | URL): Promise<KtorySession & {
  getSamples(): Promise<Record<string, string>>;
  lintSample(script: string): Promise<Diagnostic[]>;
}>;
