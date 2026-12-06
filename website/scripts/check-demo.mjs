import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const dist = new URL('../dist/', import.meta.url);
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
  } finally {
    session.dispose();
  }
}
console.log('Verified the deployed JS/WASM pair and both sample branches in all three homepage languages.');
