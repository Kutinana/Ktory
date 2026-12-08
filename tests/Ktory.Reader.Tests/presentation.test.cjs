const assert = require('node:assert/strict');
const test = require('node:test');
const { readerWithWasm } = require('./reader-env.cjs');
const wait = require('../conformance/cases/presentation/wait-discards-early-click.json');
const skippable = require('../conformance/cases/presentation/finite-skippable-lock.json');

const main = r => r.multiTrackReader.lanes.get('root');

test('escaped inline tag spellings remain visibly literal with native rich text enabled', async () => {
  const { inlinePresentation } = await import('../../src/Ktory.Reader/wwwroot/inline-text.mjs');
  const body = { content: '<b>Native</b> <.b>literal</.b>' };
  assert.equal(inlinePresentation(body, '', true).html, '<b>Native</b> &lt;.b>literal&lt;/.b>');
  const segments = { ...body, segments: [{ kind: 'text', content: body.content }] };
  assert.equal(inlinePresentation(segments, '', true).html, '<b>Native</b> &lt;.b>literal&lt;/.b>');
});

test('a Reader click reveals text through WASM, and Space during a hold is discarded', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  r.setupEventListeners();
  await r.startSession(wait.script);
  assert.equal(main(r).state.isTyping, true);
  await r.handleAdvanceAction();
  await r.flush();
  assert.equal(main(r).state.currentActiveTypingEl.innerHTML, 'first');
  assert.equal(main(r).state.isTyping, false);
  assert.equal(main(r).state.timing.phase, 'holding');
  assert.match(r.el.dockStepHint.textContent, /Waiting \(2.0s\)/);

  r.pressKey('Space');
  await r.flush();
  await r.tickRuntime(2.15);
  assert.equal(main(r).state.payload.content, 'first');
  assert.match(r.el.dockStepHint.textContent, /Space.*advance/);
  r.pressKey('Space');
  await r.flush();
  assert.equal(main(r).state.payload.content, 'second');
});

test('an inline zero pause with no visible characters still reports printing completion', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  await r.startSession(': <.wait(0)>\n: second');
  await r.flush();
  assert.equal(main(r).state.currentActivePassageEl, null);
  assert.equal(main(r).state.timing.phase, 'holding');
  await r.handleAdvanceAction();
  assert.equal(main(r).state.payload.content, 'second');
});

test('the Reader shows a core fast-forward lock and discards clicks made while locked', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  const longText = 'A'.repeat(200);
  await r.startSession(skippable.script.replace('first', longText));
  assert.equal(main(r).state.timing.canClick, false);
  assert.match(r.el.dockStepHint.textContent, /lock/i);
  await r.handleAdvanceAction();
  await r.tickRuntime(2.05);
  assert.equal(main(r).state.timing.canClick, true);
  assert.equal(main(r).state.isTyping, true);
  await r.handleAdvanceAction();
  await r.flush();
  assert.equal(main(r).state.isTyping, false);
  assert.equal(main(r).state.currentActiveTypingEl.innerHTML, longText);
});

test('the Reader shows the core next countdown and allows a fresh click to interrupt it', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  await r.startSession(': first .wait(1).next(4)\n: second');
  await r.tickRuntime(0.3);
  assert.match(r.el.dockStepHint.textContent, /Waiting/);
  await r.tickRuntime(1);
  assert.equal(main(r).state.timing.autoAdvanceSource, 'next');
  assert.match(r.el.dockStepHint.textContent, /Auto-advancing/);
  await r.handleAdvanceAction();
  await r.flush();
  assert.equal(main(r).state.payload.content, 'second');
});

test('Reader autoplay uses requestAdvance after a core wait and leaves core next in control', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  const actions = [];
  const runtime = r.window.KtoryWasm;
  const requestAdvance = runtime.requestAdvance;
  runtime.requestAdvance = (...token) => {
    actions.push(token);
    return requestAdvance(...token);
  };
  await r.startSession(': first .wait(3)\n: automatic .next(3)\n: ordinary\n: end');
  r.toggleAutoPlay();
  await r.tickRuntime(2.8);
  assert.equal(main(r).state.payload.content, 'first');
  assert.equal(actions.length, 0);
  await r.tickRuntime(0.6);
  assert.equal(main(r).state.payload.content, 'automatic');
  assert.deepEqual(actions, [[1, r.state.currentSessionId]]);
  await r.tickRuntime(2.4);
  assert.equal(main(r).state.payload.content, 'automatic');
  assert.equal(actions.length, 1);
  await r.tickRuntime(1);
  assert.equal(main(r).state.payload.content, 'ordinary');
  await r.tickRuntime(1);
  assert.equal(main(r).state.payload.content, 'ordinary');
  await r.tickRuntime(1.5);
  assert.equal(main(r).state.payload.content, 'end');
  assert.equal(actions.length, 2);
});

test('an auxiliary duration expires through WASM while Main stays on its current beat', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  const runtime = r.window.KtoryWasm;
  const releases = [];
  const releaseOutput = runtime.releaseOutput;
  runtime.releaseOutput = (...token) => {
    releases.push(token);
    return releaseOutput(...token);
  };
  await r.startSession('#.track(source=Lyrics)\n: Story\n=== Lyrics ===\n  : Lyrics .duration(2).wait(10).next');
  await r.tickRuntime(1);
  const auxiliary = [...r.multiTrackReader.lanes.values()].find(lane => lane.isPassive);
  const passage = auxiliary.state.currentActivePassageEl;
  const presentationId = auxiliary.state.currentPresentationId;
  assert.equal(passage.hidden, false);
  assert.equal(auxiliary.requiresInput, false);
  assert.equal(main(r).state.payload.content, 'Story');
  await r.tickRuntime(1.2);
  assert.equal(passage.hidden, true);
  assert.deepEqual(releases, [[presentationId, r.state.currentSessionId]]);
  assert.equal(main(r).state.payload.content, 'Story');
});

test('a directive badge hides on expiry while its minimum hold stays in effect', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  await r.startSession('#.duration(1).wait(2)\n: second');
  const directive = main(r).state.currentActivePassageEl;
  assert.ok(directive.classList.contains('passage-directive'));
  await r.tickRuntime(0.95);
  assert.equal(directive.hidden, false);
  await r.tickRuntime(0.1);
  assert.equal(directive.hidden, true);
  assert.equal(directive.style.display, 'none');
  assert.equal(main(r).state.currentActivePassageEl, directive);
  assert.equal(main(r).state.timing.canClick, false);
});
