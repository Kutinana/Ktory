import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { createKtoryWasm } from 'ktory-wasm';

const runtime = await createKtoryWasm();

function fixture(name) {
  return JSON.parse(readFileSync(new URL(`./presentation/${name}.json`, import.meta.url), 'utf8'));
}

function createSession(t) {
  const session = runtime.createSession();
  t.after(() => session.dispose());
  return session;
}

function tokenArgs({ presentationId, sessionId }) {
  return [presentationId, sessionId];
}

test('.next starts at printing completion and advances at two seconds', async t => {
  const session = createSession(t);
  assert.deepEqual(await session.tick(1, 'missing'), {});
  const { script, steps } = fixture('next-starts-after-printing');
  const first = await session.start(script);
  assert.equal(first.timing.phase, 'printing');
  assert.equal(first.activePresentations[0].timing.phase, 'printing');
  assert.equal((await session.tick(3, first.sessionId)).presentationId, first.presentationId);
  const holding = await session.printed(...tokenArgs(first));
  assert.equal(holding.timing.phase, 'holding');
  assert.equal(holding.timing.autoAdvanceSource, 'next');
  assert.equal(holding.timing.autoAdvanceRemaining, steps[4].expect.state.presentation.autoAdvanceRemaining);
  assert.equal((await session.tick(1, first.sessionId)).timing.autoAdvanceRemaining, 1);
  const second = await session.tick(1, first.sessionId);
  assert.equal(second.payload.content, 'second');
  assert.equal(second.timing.phase, 'printing');
  assert.deepEqual(second.outputEvents.map(output => output.payload?.content), ['second']);
  const stale = await session.printed(...tokenArgs(first));
  assert.equal(stale.timing.phase, 'printing');
  assert.deepEqual(stale.presentationEvents, []);
  assert.equal(first.activePresentations[0].timing.phase, 'printing');
});

test('.wait discards early clicks and host advance requests', async t => {
  const session = createSession(t);
  const { script } = fixture('wait-discards-early-click');
  const first = await session.start(script.replace('.wait(2)', '.wait(1)'));
  assert.equal((await session.requestAdvance(...tokenArgs(first))).timing.phase, 'printing');
  await session.printed(...tokenArgs(first));
  const early = await session.click(...tokenArgs(first));
  assert.equal(early.timing.canClick, false);
  assert.equal(early.timing.minimumHoldRemaining, 1);
  assert.deepEqual(early.presentationEvents, []);
  assert.equal((await session.requestAdvance(...tokenArgs(first))).presentationId, first.presentationId);
  const ready = await session.tick(1, first.sessionId);
  assert.equal(ready.presentationId, first.presentationId);
  assert.equal(ready.timing.canClick, true);
  assert.equal((await session.click(...tokenArgs(first))).payload.content, 'second');
});

test('.wait gates automatic advance even when .next is already due', async t => {
  const session = createSession(t);
  const { script } = fixture('next-and-wait-run-concurrently');
  for (const [source, delay] of [[': first .wait(1).next\n: second', 1], [script, 2]]) {
    const first = await session.start(source);
    const holding = await session.printed(...tokenArgs(first));
    assert.equal(holding.timing.autoAdvance, true);
    assert.equal(holding.timing.autoAdvanceRemaining, delay);
    const beforeEnd = await session.tick(delay - 0.25, first.sessionId);
    assert.equal(beforeEnd.timing.autoAdvanceRemaining, 0.25);
    assert.equal(beforeEnd.payload.content, 'first');
    assert.equal((await session.tick(0.25, first.sessionId)).payload.content, 'second');
  }
});

test('estimated .wait rescales on primary refresh and preserves fixed .next', async t => {
  const session = createSession(t);
  const { script, steps } = fixture('estimated-wait-and-secondary-refresh');
  const first = await session.start(script.replace('.wait.next', '.wait().next').replace('壱弐参', 'あいうえおかきくけこさしすせ'), 'en');
  const holding = await session.printed(...tokenArgs(first));
  assert.equal(holding.timing.usesEstimatedWait, true);
  assert.equal(holding.timing.minimumHoldRemaining, steps[2].expect.state.presentation.minimumHoldRemaining);
  await session.tick(0.25, first.sessionId);
  const secondary = await session.setSecondaryLanguage('ja', ...tokenArgs(first));
  assert.equal(secondary.timing.minimumHoldRemaining, 0.75);
  const refreshed = await session.setLanguage('ja', ...tokenArgs(first));
  assert.equal(refreshed.payload.text.primary.actualLanguage, 'ja');
  assert.equal(refreshed.timing.minimumHoldRemaining, 1.5);
  assert.equal(refreshed.timing.autoAdvanceRemaining, 3.75);
  const unlocked = await session.tick(1.5, first.sessionId);
  assert.equal(unlocked.timing.canClick, true);
  await session.setLanguage('en', ...tokenArgs(first));
  const changedAgain = await session.setLanguage('ja', ...tokenArgs(first));
  assert.equal(changedAgain.timing.minimumHoldRemaining, 0);
  assert.equal(changedAgain.timing.autoAdvanceRemaining, 2.25);
  assert.equal((await session.requestAdvance(...tokenArgs(first))).payload.content, 'after');
});

test('a finite .skippable lock drops clicks and then emits one fastForward', async t => {
  const session = createSession(t);
  const { script } = fixture('finite-skippable-lock');
  const first = await session.start(script.replace('.skippable(false, 2)', '.skippable(enabled=false, seconds=1)'));
  assert.equal(first.timing.fastForwardLockRemaining, 1);
  assert.equal(first.timing.canClick, false);
  assert.deepEqual((await session.click(...tokenArgs(first))).presentationEvents, []);
  assert.equal((await session.tick(0.75, first.sessionId)).timing.fastForwardLockRemaining, 0.25);
  assert.equal((await session.tick(0.25, first.sessionId)).timing.canClick, true);
  const skipped = await session.click(...tokenArgs(first));
  assert.equal(skipped.timing.phase, 'holding');
  assert.equal(skipped.presentationId, first.presentationId);
  assert.deepEqual(skipped.presentationEvents, [{
    kind: 'fastForward', token: first.activePresentations[0].token, laneId: first.activePresentations[0].laneId
  }]);
  assert.deepEqual((await session.printed(...tokenArgs(first))).presentationEvents, []);
});

test('an unlimited fast-forward lock is exposed as Infinity', async t => {
  const session = createSession(t);
  const first = await session.start(fixture('infinite-skippable-lock').script);
  const stillPrinting = await session.tick(10, first.sessionId);
  assert.equal(stillPrinting.timing.fastForwardLockRemaining, Infinity);
  assert.equal(stillPrinting.activePresentations[0].timing.fastForwardLockRemaining, Infinity);
  assert.equal(stillPrinting.retainedPresentations[0].timing.fastForwardLockRemaining, Infinity);
  assert.equal((await session.printed(...tokenArgs(first))).timing.canClick, true);
});

test('.duration waits for printing and expires even after story completion', async t => {
  const session = createSession(t);
  const { script } = fixture('duration-after-printing');
  const first = await session.start(script.split('\n')[0]);
  assert.equal(first.hasPendingDisplayLifetime, true);
  assert.deepEqual((await session.tick(4, first.sessionId)).presentationEvents, []);
  await session.printed(...tokenArgs(first));
  const completed = await session.click(...tokenArgs(first));
  assert.equal(completed.status, 'Completed');
  assert.equal(completed.hasPendingDisplayLifetime, true);
  assert.deepEqual((await session.tick(1, first.sessionId)).presentationEvents, []);
  const hidden = await session.tick(1, first.sessionId);
  assert.equal(hidden.hasPendingDisplayLifetime, false);
  assert.deepEqual(hidden.presentationEvents, [{
    kind: 'hide', token: first.activePresentations[0].token, laneId: first.activePresentations[0].laneId
  }]);
  assert.deepEqual((await session.releaseOutput(...tokenArgs(first))).presentationEvents, []);
});

test('fastForward precedes the hide of a zero-duration display', async t => {
  const session = createSession(t);
  const first = await session.start(': short .duration(0).next\n: after');
  const after = await session.click(...tokenArgs(first));
  const { token, laneId } = first.activePresentations[0];
  assert.deepEqual(after.presentationEvents, [
    { kind: 'fastForward', token, laneId },
    { kind: 'hide', token, laneId }
  ]);
  assert.equal(after.payload.content, 'after');
  assert.equal(after.timing.phase, 'printing');
});

test('#AUTO ends at its boundary and directive beats default to automatic', async t => {
  const session = createSession(t);
  const { script } = fixture('automatic-region-expiration');
  const one = await session.start(script);
  assert.equal(one.timing.autoAdvanceSource, 'autoRegion');
  assert.equal(one.timing.autoAdvance, true);
  await session.printed(...tokenArgs(one));
  const two = await session.tick(1, one.sessionId);
  assert.equal(two.payload.content, 'two');
  await session.printed(...tokenArgs(two));
  const three = await session.tick(1, two.sessionId);
  assert.equal(three.payload.content, 'three');
  assert.equal(three.timing.autoAdvance, false);
  const directive = await session.start(fixture('directive-advances-without-user-input').script);
  assert.equal(directive.timing.autoAdvanceSource, 'directive');
  const emptyDirective = await session.tick(1, directive.sessionId);
  assert.equal(emptyDirective.payload.stepType, 1);
  assert.equal(emptyDirective.timing.autoAdvanceSource, 'directive');
  assert.equal((await session.tick(0, directive.sessionId)).payload.content, 'input');
});

test('tick delivers clock beats before their automatic advances', async t => {
  const session = createSession(t);
  const { script } = fixture('multi-tick-orders-clock-then-advances');
  const first = await session.start(script);
  const gated = await session.printed(...tokenArgs(first));
  assert.equal(gated.status, 'WaitingForClock');
  const clocked = await session.tick(1, first.sessionId);
  assert.equal(clocked.clocks[0].position, 1);
  assert.deepEqual(clocked.outputEvents.flatMap(out => out.payload?.content ? [out.payload.content] : []), ['do']);
  const drained = await session.tick(0, first.sessionId);
  assert.deepEqual(drained.outputEvents.flatMap(out => out.payload?.content ? [out.payload.content] : []), ['after']);
  assert.equal(drained.payload.content, 'after');
  assert.equal(drained.timing.phase, 'printing');
});

test('tick advances external clocks and leaves auxiliary input timing to the sequencer', async t => {
  const session = createSession(t);
  const main = await session.start([
    '#.clock(name=song, source=audio)',
    '#.track(source=Lyrics, name=lyric)',
    ': main .wait(3)',
    '-> end',
    '=== Lyrics ===',
    '  : cue .at(2, clock=song).wait(100).next(100).duration(1)'
  ].join('\n'));
  const first = await session.tick(0, main.sessionId);
  assert.equal(first.payload.content, 'main');
  await session.printed(...tokenArgs(first));
  const stale = await session.tick(10, 'stale', { audio: 10 });
  assert.equal(stale.timing.minimumHoldRemaining, 3);
  assert.equal(stale.outputEvents.length, 0);
  const cue = await session.tick(0.5, first.sessionId, { audio: 2 });
  const aux = cue.outputEvents.find(out => out.payload?.content === 'cue');
  assert.ok(aux);
  assert.equal(cue.timing.minimumHoldRemaining, 2.5);
  assert.equal(cue.retainedPresentations.find(lane => lane.laneId === aux.trackId).timing, null);
  assert.equal(cue.outputEvents.some(out => out.kind === 2 && out.trackId === aux.trackId), true);
  await session.printed(...tokenArgs(aux.token));
  const hidden = await session.tick(1, first.sessionId, { audio: 2 });
  assert.deepEqual(hidden.presentationEvents, [{ kind: 'hide', token: aux.token, laneId: aux.trackId }]);
});

test('an auxiliary evaluation defers a due Main advance until the host answers', async t => {
  const session = createSession(t);
  const main = await session.start([
    '#.clock(name=song).track(source=Aux)',
    ': main .next(2)',
    ': after',
    '-> end',
    '=== Aux ===',
    '  : cue .at(1, clock=song)',
    '  #if testme',
    '    : evaluated'
  ].join('\n'));
  await session.printed(...tokenArgs(main));
  const pending = await session.tick(2, main.sessionId);
  assert.equal(pending.status, 'WaitingForEvaluation');
  const [request] = pending.evaluationRequests;
  assert.equal(request.expression, 'testme');
  const answered = await session.provideEvaluations(main.sessionId, { [request.requestId]: true });
  assert.equal(answered.payload.content, 'main');
  assert.equal((await session.tick(0, main.sessionId)).payload.content, 'after');
});

test('legacy step and snapshot restore synchronize presentation tokens', async t => {
  const session = createSession(t);
  const first = await session.start(': first .wait(4)\n: second .next(1)');
  const snapshot = (await session.exportSnapshot()).snapshot;
  const second = await session.step(...tokenArgs(first));
  assert.equal(second.payload.content, 'second');
  assert.equal(second.timing.phase, 'printing');
  assert.equal((await session.printed(...tokenArgs(first))).timing.phase, 'printing');
  const restored = await session.restoreSnapshot(snapshot);
  assert.notEqual(restored.sessionId, first.sessionId);
  assert.equal(restored.timing.phase, 'printing');
  assert.equal((await session.printed(...tokenArgs(restored))).timing.minimumHoldRemaining, 4);
  await session.tick(1, restored.sessionId);
  const edited = await session.refreshDialogue(': edited .wait(4)\n: second .next(1)');
  assert.equal(edited.payload.content, 'edited');
  assert.equal(edited.timing.minimumHoldRemaining, 3);
});

test('a legacy step supersedes a queued directive advance', async t => {
  const session = createSession(t);
  const directive = await session.start('#first\n: second .next(1)\n: third');
  const second = await session.step(...tokenArgs(directive));
  assert.equal(second.payload.content, 'second');
  await session.printed(...tokenArgs(second));
  const third = await session.tick(1, second.sessionId);
  assert.equal(third.payload.content, 'third');
});
