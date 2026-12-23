import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import * as api from 'ktory-wasm';

const { createKtoryWasm, KtoryError } = api;
function errorCode(code) {
  return error => error instanceof KtoryError && error.code === code && Boolean(error.message);
}

test('package entry points load the bundled WASM and isolate sessions', async t => {
  assert.deepEqual(Object.keys(api).sort(), ['KtoryError', 'createKtoryWasm']);
  const asset = new URL(import.meta.resolve('ktory-wasm/ktory_wasm.wasm'));
  for (const source of [asset, await readFile(asset)]) {
    assert.deepEqual((await createKtoryWasm(source)).lint(': Hello'), []);
  }
  await assert.rejects(createKtoryWasm(new Uint8Array([0])), errorCode('WASM_LOAD'));
  const runtime = await createKtoryWasm();
  const session = runtime.createSession();
  const other = runtime.createSession();
  t.after(() => { session.dispose(); other.dispose(); });
  assert.deepEqual(await session.step(), {});
  await assert.rejects(session.exportSnapshot(), errorCode('SESSION'));

  const opening = await session.start([
    '@defaultLang: en', '#.clock(name=music, source=audio)', '#if hasKey', '  : Welcome',
    '    @ja: ようこそ', '#choice', '  + [Enter]', '    : Inside .at(2, clock=music)', ': Done'
  ].join('\n'), 'en', null, 'ja');
  assert.equal(opening.status, 'WaitingForEvaluation');
  const [request] = opening.evaluationRequests;
  assert.equal(request.expression, 'hasKey');
  const first = await session.provideEvaluations(opening.sessionId, { [request.requestId]: true });
  assert.equal(first.payload.text.secondary.content, 'ようこそ');
  const menu = await session.step(first.presentationId, first.sessionId);
  const { snapshot } = await session.exportSnapshot();
  const option = menu.choice.options[0].id;
  const waiting = await session.choice(option, menu.presentationId, menu.sessionId);
  assert.equal(waiting.status, 'WaitingForClock');
  assert.equal((await session.advanceClocks(5, menu.sessionId)).status, 'WaitingForClock');
  const inside = await session.reportClockPosition('audio', 2, menu.sessionId);
  assert.equal(inside.payload.content, 'Inside');
  const restored = await session.restoreSnapshot(snapshot);
  assert.equal(restored.scriptChanged, false);
  assert.notEqual(restored.sessionId, menu.sessionId);
  assert.equal(restored.outputEvents[0].kind, 4);
  assert.equal((await session.choice(option, menu.presentationId, menu.sessionId)).status, 'AwaitingChoice');
  await assert.rejects(session.restoreSnapshot('{'), errorCode('SESSION'));
  assert.equal((await session.choice(option, restored.presentationId, restored.sessionId)).status, 'WaitingForClock');
  await assert.rejects(session.advanceClocks(NaN, restored.sessionId), errorCode('INVALID_ARGUMENT'));
  await assert.rejects(session.start('-> nowhere'), errorCode('SESSION'));
  assert.deepEqual(await session.step(), {});
  assert.equal((await other.start(': Other')).payload.content, 'Other');
  session.dispose();
  session.dispose();
  await assert.rejects(session.step(), errorCode('DISPOSED'));
  await assert.rejects(session.lint(''), errorCode('DISPOSED'));
});

test('a pending conditional batch survives a snapshot and resumes in branch order', async t => {
  const runtime = await createKtoryWasm();
  const session = runtime.createSession();
  t.after(() => session.dispose());
  const opening = await session.start([
    '#if false', '  : Unreachable',
    '#elif first', '  : <.b>First</.b>', '  : Still in branch',
    '#elif second', '  : Second', '#else', '  : Fallback',
    '#choice', '  #if enabled', '    + [Enter]', '  #else', '    + [Leave]', ': After'
  ].join('\n'));
  assert.equal(opening.status, 'WaitingForEvaluation');
  assert.deepEqual(opening.evaluationRequests.map(request => request.expression), ['first', 'second']);
  const second = opening.evaluationRequests[1];
  const partial = await session.provideEvaluations(opening.sessionId, { [second.requestId]: true });
  assert.equal(partial.status, 'WaitingForEvaluation');
  const { snapshot } = await session.exportSnapshot();
  const restored = await session.restoreSnapshot(snapshot);
  assert.equal(restored.status, 'WaitingForEvaluation');
  assert.notEqual(restored.sessionId, opening.sessionId);
  assert.deepEqual(restored.evaluationRequests.map(request => request.expression), ['first', 'second']);
  assert.ok(restored.evaluationRequests.every(request => request.sessionId === restored.sessionId));
  const chosen = await session.provideEvaluations(restored.sessionId,
    Object.fromEntries(restored.evaluationRequests.map(request => [request.requestId, true])));
  assert.equal(chosen.payload.content, 'First');
  assert.deepEqual(chosen.payload.text.primary.segments, [
    { kind: 'tag', name: 'b', positionalArgs: [], namedArgs: {} },
    { kind: 'text', content: 'First', isLiteral: false },
    { kind: 'endTag', name: 'b' }
  ]);
  const midBranch = await session.exportSnapshot();
  const expectedNext = await session.step(chosen.presentationId, chosen.sessionId);
  const resumed = await session.restoreSnapshot(midBranch.snapshot);
  const actualNext = await session.step(resumed.presentationId, resumed.sessionId);
  assert.equal(actualNext.payload.content, expectedNext.payload.content);
  assert.equal(actualNext.payload.content, 'Still in branch');
  const evaluatingMenu = await session.step(actualNext.presentationId, actualNext.sessionId);
  assert.deepEqual(evaluatingMenu.evaluationRequests.map(request => request.expression), ['enabled']);
  const [enabled] = evaluatingMenu.evaluationRequests;
  const menu = await session.provideEvaluations(evaluatingMenu.sessionId, { [enabled.requestId]: true });
  const savedMenu = await session.exportSnapshot();
  const restoredMenu = await session.restoreSnapshot(savedMenu.snapshot);
  assert.deepEqual(restoredMenu.evaluationRequests, []);
  assert.deepEqual(restoredMenu.choice.options.map(option => option.canSelect), [true, false]);
});

test('lint returns located diagnostics and malformed project inputs are recoverable', async () => {
  const runtime = await createKtoryWasm();
  const [syntax] = runtime.lint('-> nowhere');
  assert.equal(syntax.line, 1);
  assert.equal(syntax.severity, 1);
  assert.equal(typeof syntax.code, 'string');
  const declarations = runtime.lintWithDeclarations('#.door', { tags: {} });
  assert.equal(declarations.scriptDiagnostics[0].code, 'KTR_W007');
  assert.equal(runtime.lintWithDeclarations('', '{').declarationErrors[0].code, 'KTR_D001');
  for (const invalid of ['{', '[]', { bad: 1 }]) {
    assert.throws(() => runtime.lintWithProjectDeclarations('', invalid), errorCode('INVALID_ARGUMENT'));
  }
  const { declarationDiagnostics } = runtime.lintWithProjectDeclarations('', { 'room/ktory.tags.json': '{' });
  assert.equal(declarationDiagnostics[0].path, 'room/ktory.tags.json');
  assert.equal(declarationDiagnostics[0].diagnostic.code, 'KTR_D001');
});

test('lint exposes each legacy rewrite and the guarded menu notice', async () => {
  const runtime = await createKtoryWasm();
  const fixes = runtime.lint('? {open} #choice.loop\n  * [Enter]\n: **Text**')
    .filter(diagnostic => diagnostic.fix);
  assert.deepEqual(fixes.map(({ line, severity }) => [line, severity]), [[1, 1], [3, 1]]);
  assert.match(fixes[0].fix.replacement, /#choice\.loop\n  #if open/);
  assert.match(fixes[0].fix.notice, /condition is false/);
  assert.equal(fixes[1].fix.replacement, '<.b>Text</.b>');
  assert.equal(fixes[1].fix.notice, undefined);
});

test('createSession defaults to mutable isolated snapshots and supports opt-in frozenViews', async t => {
  const runtime = await createKtoryWasm();
  const mutable = runtime.createSession();
  const frozen = runtime.createSession({ frozenViews: true });
  t.after(() => { mutable.dispose(); frozen.dispose(); });

  const twoLine = await mutable.start(': First line\n: Second line');
  assert.deepEqual(twoLine.recentTags.splice(0), []);
  assert.deepEqual(twoLine.clocks.splice(0), []);

  const turn1 = await mutable.start('#.clock(name=timer)\n: One .cue\n: Two');
  assert.equal(turn1.recentTags.length, 1);
  assert.equal(turn1.clocks.length, 1);
  turn1.recentTags.splice(0);
  turn1.clocks.splice(0);
  turn1.payload.text.primary.content = 'Mutated';
  turn1.activePresentations.splice(0);
  turn1.visitedItems.push('fake');

  const turn2 = await mutable.tick(0, turn1.sessionId);
  assert.equal(turn2.recentTags.length, 1);
  assert.equal(turn2.recentTags[0].name, 'cue');
  assert.equal(turn2.clocks.length, 1);
  assert.equal(turn2.clocks[0].name, 'timer');
  assert.equal(turn2.payload.text.primary.content, 'One');
  assert.equal(turn2.activePresentations.length, 1);
  assert.deepEqual(turn2.visitedItems, []);
  assert.equal(turn1.payload.text.primary.content, 'Mutated');

  const f1 = await frozen.start('#.clock(name=timer)\n: One .cue\n: Two');
  assert.equal(Object.isFrozen(f1.payload), true);
  assert.equal(Object.isFrozen(f1.payload.text.primary), true);
  assert.equal(Object.isFrozen(f1.recentTags), true);
  assert.equal(Object.isFrozen(f1.clocks), true);
  assert.equal(Object.isFrozen(f1.activePresentations), true);
  assert.equal(Object.isFrozen(f1.activePresentations[0]), true);
  assert.equal(Object.isFrozen(f1.visitedItems), true);
  assert.throws(() => f1.recentTags.splice(0), TypeError);
  assert.throws(() => f1.clocks.splice(0), TypeError);
  assert.throws(() => { f1.payload.text.primary.content = 'Mutated'; }, TypeError);

  const f2 = await frozen.tick(0, f1.sessionId);
  assert.equal(f2.payload, f1.payload);
  assert.equal(f2.recentTags, f1.recentTags);
  assert.equal(f2.clocks, f1.clocks);
  assert.equal(f2.activePresentations[0].payload, f1.payload);
});
