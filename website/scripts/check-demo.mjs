import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createInlinePlayback, inlinePresentation } from '../../src/Ktory.Reader/wwwroot/inline-text.mjs';
import { hasLocalRuntime } from './prepare-runtime.mjs';

const dist = new URL('../dist/', import.meta.url);
const localRuntime = hasLocalRuntime();
const fixture = localRuntime
  ? await readFile(new URL('../../samples/inline-conditions.ktr', import.meta.url), 'utf8')
  : null;
for (const [locale, page, sample] of [
  ['zh', 'index.html', 'sample.ktr'],
  ['en', 'en/index.html', 'sample.en.ktr'],
  ['ja', 'ja/index.html', 'sample.ja.ktr'],
]) {
  const html = await readFile(new URL(page, dist), 'utf8');
  function asset(name) {
    const match = html.match(new RegExp(`data-${name}="/([^"]+)"`));
    assert.ok(match, `Missing local ${name} asset in ${page}`);
    return new URL(match[1], dist);
  }
  // Exercise the exact module and binary that Vercel will serve together.
  const { createKtoryWasm } = await import(asset('wrapper'));
  const runtime = await createKtoryWasm(await readFile(asset('wasm')));
  const script = await readFile(new URL(`../src/assets/${sample}`, import.meta.url), 'utf8');
  const session = runtime.createSession();
  try {
    assert.deepEqual(runtime.lint(script), []);
    let turn = await session.start(script, locale);
    const opening = inlinePresentation(turn.payload.text.primary);
    let visible;
    const playback = createInlinePlayback(opening, html => { visible = html; }, () => {});
    try {
      playback.start();
      assert.ok(visible && opening.html.startsWith(visible) && visible !== opening.html,
        `${locale} must reveal the plain opening incrementally`);
    } finally {
      playback.cancel();
    }
    for (let beat = 0; beat < 3; beat++) {
      assert.equal(turn.status, 'SuspendedAtBeat');
      turn = await session.step(turn.presentationId, turn.sessionId);
    }
    assert.equal(turn.choice.options.length, 2);
    const choose = option => session.choice(turn.choice.options[option].id, turn.presentationId, turn.sessionId);
    turn = await choose(1);
    turn = await session.step(turn.presentationId, turn.sessionId);
    assert.equal(turn.status, 'AwaitingChoice');
    turn = await choose(0);
    assert.equal((await session.step(turn.presentationId, turn.sessionId)).status, 'Completed');
    if (fixture) {
      turn = await session.start(fixture, locale, null, null, 1);
      assert.equal(turn.status, 'SuspendedAtBeat', `${locale} must enter the shared inline fixture`);
      const first = inlinePresentation(turn.payload.text.primary);
      assert.equal(first.waitSeconds, 0.5);
      assert.deepEqual(first.parts.filter(part => typeof part === 'number'), [0.2, 0, 0.3]);
      assert.match(first.html, /<b>.+<\/b>/);
      if (locale === 'ja') assert.match(first.html, /<ruby>灯り<rt>あかり<\/rt><\/ruby>/);
      turn = await session.step(turn.presentationId, turn.sessionId);
      assert.equal(turn.payload.content, { zh: '钥匙在你手里。', en: 'You have the key.', ja: '鍵は手の中にある。' }[locale]);
      turn = await session.step(turn.presentationId, turn.sessionId);
      assert.equal(turn.status, 'AwaitingChoice');
      assert.equal(turn.choice.options.length, 2);
      assert.match(inlinePresentation(turn.choice.options[0].text.primary).html, locale === 'ja' ? /<ruby>/ : /<b>/);
      turn = await choose(0);
      assert.equal(turn.payload.content, { zh: '门开了。', en: 'The door opens.', ja: '扉が開いた。' }[locale]);
    }
  } finally {
    session.dispose();
  }
}
console.log('Verified the deployed JS/WASM pair and both sample branches in all three homepage languages.');
if (fixture) console.log('Verified the shared inline and conditional fixture in all three homepage languages.');
