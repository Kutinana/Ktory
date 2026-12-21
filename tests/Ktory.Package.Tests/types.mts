import { createKtoryWasm, KtoryError, type KtorySession, type SessionState, type PresentationPhase } from 'ktory-wasm';

const runtime = await createKtoryWasm(new Uint8Array());
const session: KtorySession = runtime.createSession();
const state: SessionState = await session.start(': Hello');
const automatic: SessionState['requestedLanguage'] = null;
const original = await session.setLanguage(automatic, state.presentationId, state.sessionId);
original.requestedLanguage?.toLowerCase();
const result = await session.step(state.presentationId, state.sessionId);
if (result.status === 'SuspendedAtBeat') result.payload?.text.primary.content.toUpperCase();
for (const segment of result.payload?.text.primary.segments ?? []) {
  switch (segment.kind) {
    case 'text': segment.isLiteral && segment.content.toUpperCase(); break;
    case 'tag': segment.positionalArgs.length; break;
    case 'endTag': segment.name.toUpperCase(); break;
  }
}
await session.reportClockPosition('music', 1, state.sessionId);
await session.advanceClocks(0, state.sessionId, { music: null });
const [presentationId, sessionId] = [state.presentationId, state.sessionId];
await session.printed(presentationId, sessionId);
await session.click(presentationId, sessionId);
await session.requestAdvance(presentationId, sessionId);
const tick = await session.tick(0.5, sessionId, { music: 1 });
const phase: PresentationPhase | undefined = tick.activePresentations?.[0]?.timing?.phase;
if (phase === 'holding') tick.timing?.minimumHoldRemaining.toFixed(1);
for (const event of tick.presentationEvents ?? []) {
  if (event.kind === 'hide') await session.releaseOutput?.(event.token.presentationId, event.token.sessionId);
}
await session.releaseOutput?.(state.presentationId, state.sessionId);
const observed = await session.observe?.();
const revised = await session.refreshDialogue?.(': Edited');
if (observed && revised) revised.payload?.text.primary.content.toUpperCase();
const { snapshot } = await session.exportSnapshot();
const changed: boolean = (await session.restoreSnapshot(snapshot)).scriptChanged;
runtime.lintWithDeclarations('', { tags: { sound: { params: [{ name: 'file', type: 'string' }] } } });
runtime.lintWithProjectDeclarations('', { 'ktory.tags.json': '{}' }).declarationDiagnostics[0]?.path;
const fix = runtime.lint('? {open} #choice.loop\n  * [Enter]')[0]?.fix;
if (fix) fix.replacement.includes('#if') && fix.notice?.toUpperCase();
try { await session.provideEvaluations(state.sessionId, { 1: changed }); }
catch (error) { if (error instanceof KtoryError) error.code.toLowerCase(); }
// @ts-expect-error Numeric expressions require a finite number supplied by the host.
await session.reportClockPosition('music', '1', state.sessionId);
// @ts-expect-error Reader sample catalogs are outside the public package API.
runtime.getSamples();
session.dispose();
