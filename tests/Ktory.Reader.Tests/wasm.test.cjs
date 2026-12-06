const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const test = require('node:test');
const { pathToFileURL } = require('node:url');

const site = path.resolve(__dirname, '../../artifacts/reader/wwwroot');
const wasmPath = path.join(site, 'ktory_wasm.wasm');
const gluePath = path.join(site, 'ktory-wasm.js');
const samplesPath = path.join(site, 'samples.json');

test('Rust WASM reader round-trips sessions, clocks, snapshots and lint', async t => {
  try {
    await Promise.all([wasmPath, gluePath, samplesPath].map(file => fs.access(file)));
  } catch (error) {
    if (process.env.CI || error.code !== 'ENOENT') throw error;
    return t.skip('Run node scripts/build-reader.mjs to assemble the reader WASM and samples.');
  }

  const { createKtoryWasm, createReaderWasm } = await import(pathToFileURL(gluePath));
  const [wasm, samples] = await Promise.all([fs.readFile(wasmPath), fs.readFile(samplesPath)]);
  const runtime = await createKtoryWasm(wasm);
  const session = runtime.createSession();
  const other = runtime.createSession();
  t.after(() => {
    session.dispose();
    other.dispose();
  });

  const script = [
    '@defaultLang: zh',
    '#.clock(name=cue, source=music.position)',
    ': 开始',
    '  @en: Start',
    '#choice',
    '  + [继续]',
    '    : 继续 .at(2, clock=cue)',
    '      @en: Continue',
    ': 结束'
  ].join('\n');

  assert.deepEqual(await session.step(), {});
  const started = await session.start(script, 'zh');
  const { sessionId, presentationId } = started;
  assert.equal(started.status, 'SuspendedAtBeat');
  assert.equal(started.payload.content, '开始');
  assert.notEqual((await other.start(': Another story', 'en')).sessionId, sessionId);

  const translated = await session.setLanguage('en', presentationId, sessionId);
  assert.equal(translated.payload.content, 'Start');
  const bilingual = await session.setSecondaryLanguage('zh', translated.presentationId, sessionId);
  assert.equal(bilingual.payload.text.secondary.content, '开始');

  const menu = await session.step(bilingual.presentationId, sessionId);
  assert.equal(menu.status, 'AwaitingChoice');
  const { snapshot } = await session.exportSnapshot();
  assert.equal(typeof snapshot, 'string');
  const waiting = await session.choice(menu.choice.options[0].id, menu.presentationId, sessionId, 0,
    { 'music.position': 0 });
  assert.equal(waiting.status, 'WaitingForClock');
  assert.equal(waiting.pendingClockGates[0].position, 2);

  await session.reportClockPosition('music.position', 1, sessionId);
  const unchanged = await session.advanceClocks(0, sessionId);
  assert.equal(unchanged.pendingClockGates[0].clockPosition, 1);
  const cue = await session.advanceClocks(0, sessionId, { 'music.position': 2 });
  assert.equal(cue.payload.content, 'Continue');
  const restored = await session.restoreSnapshot(snapshot);
  assert.equal(restored.scriptChanged, false);
  assert.equal(restored.status, 'AwaitingChoice');
  assert.equal((await session.choice(restored.choice.options[0].id, restored.presentationId, restored.sessionId))
    .status, 'WaitingForClock');
  const replayed = await session.reportClockPosition('music.position', 2, restored.sessionId, 0,
    { 'music.position': 1 });
  assert.equal(replayed.payload.content, 'Continue');
  const ending = await session.step(replayed.presentationId, replayed.sessionId, 0);
  assert.equal(ending.payload.content, '结束');
  await assert.rejects(session.start('-> Missing'), /\(Line: 1, Column: 1\)$/);
  assert.deepEqual(await session.step(), {});
  assert.deepEqual(await session.setLanguage('en'), {});
  assert.equal((await session.start(': 新故事', 'zh')).payload.content, '新故事');

  const autoScript = [
    '#AUTO',
    ': 自动播放。',
    '#AUTO.wait',
    ': 估算阅读时间。',
    '#AUTO.wait(seconds=3.5)',
    ': 固定3.5秒。',
    '#AUTO_END'
  ].join('\n');
  let auto = await session.start(autoScript, 'zh');
  for (const [content, useEstimatedReadingTime, defaultWaitSeconds] of [
    ['自动播放。', false, 0],
    ['估算阅读时间。', true, 0],
    ['固定3.5秒。', false, 3.5]
  ]) {
    assert.equal(auto.status, 'SuspendedAtBeat');
    assert.equal(auto.payload.content, content);
    for (const policy of [auto.autoPolicy, auto.payload.autoPolicy]) {
      assert.equal(policy.enabled, true);
      assert.equal(policy.useEstimatedReadingTime, useEstimatedReadingTime);
      assert.equal(policy.defaultWaitSeconds, defaultWaitSeconds);
      assert.ok(!Object.hasOwn(policy, 'scopeBlock'));
    }
    auto = await session.step(auto.presentationId, auto.sessionId);
  }
  assert.equal(auto.status, 'Completed');
  assert.equal(auto.autoPolicy, null);

  const browserApi = await createReaderWasm(wasm, new URL(`data:application/json;base64,${samples.toString('base64')}`));
  t.after(() => browserApi.dispose());
  const catalog = await browserApi.getSamples();
  assert.deepEqual(Object.keys(catalog), ['磷光']);
  const bundled = catalog['磷光'];
  assert.equal(bundled, await fs.readFile(path.resolve(__dirname, '../../samples/sample.ktr'), 'utf8'));
  const opening = await browserApi.start(bundled, 'en', null, 'ja');
  assert.equal(opening.status, 'SuspendedAtBeat');
  assert.equal(opening.payload.tags[0].name, 'playBgm');
  const delay = await browserApi.step(opening.presentationId, opening.sessionId);
  assert.deepEqual(delay.payload.tags.map(tag => tag.name), ['wait', 'next']);
  const progressed = await browserApi.advanceClocks(2, delay.sessionId, { 'music.position': 2 });
  assert.equal(progressed.presentationId, delay.presentationId);
  assert.deepEqual(progressed.outputEvents, []);
  const intro = await browserApi.step(progressed.presentationId, progressed.sessionId);
  assert.match(intro.payload.content, /^Seven years ago/);
  assert.equal(intro.payload.text.secondary.actualLanguage, 'ja');
  assert.deepEqual(await browserApi.lintSample(bundled), []);
  assert.deepEqual(await browserApi.lintSample('#.playBgm(theme)'), []);
  assert.deepEqual(await browserApi.lintSample('@tagCheck: off\n#.unlisted'), []);
  catalog.uploaded = script;
  assert.equal((await browserApi.getSamples()).uploaded, undefined);
  const undeclared = '#.unlisted';
  assert.deepEqual(runtime.lint(undeclared), []);
  const lintSample = await browserApi.lintSample(undeclared);
  assert.ok(lintSample.some(item => item.code === 'KTR_W007' && item.severity === 2));
  const { declarations } = JSON.parse(samples);
  assert.deepEqual(runtime.lintWithDeclarations(undeclared, declarations).scriptDiagnostics, lintSample);
  assert.deepEqual(runtime.lintWithProjectDeclarations(undeclared, { 'ktory.tags.json': declarations }).scriptDiagnostics,
    lintSample);

  await t.test('expired input cannot advance clocks or release an auxiliary track', async () => {
    const menu = await session.start([
      '#.clock(name=timer)', '#.clock(name=song, source=music.position)',
      '#.track(source=Timed)', '#.track(source=Lyrics)',
      '#choice', '  * [Enter]', '    : first', '    : second',
      '=== Timed ===', '  : timer .at(5, clock=timer)',
      '=== Lyrics ===', '  : lyric .at(5, clock=song)'
    ].join('\n'));
    const option = menu.choice.options[0].id;
    const token = [menu.presentationId, menu.sessionId];
    const first = await session.choice(option, ...token);
    const timedInput = [...token, 5, { 'music.position': 5 }];
    for (const stale of [
      await session.step(...timedInput),
      await session.choice(option, ...timedInput),
      await session.break(...timedInput)
    ]) {
      assert.equal(stale.presentationId, first.presentationId);
      assert.deepEqual(stale.clocks, first.clocks);
      assert.equal(stale.pendingClockGates.length, 2);
      assert.deepEqual(stale.outputEvents, []);
    }
    const next = await session.step(first.presentationId, first.sessionId, 5, { 'music.position': 5 });
    assert.equal(next.payload.content, 'second');
    assert.deepEqual(next.outputEvents.filter(e => !e.isMain && e.payload).map(e => e.payload.content), ['timer', 'lyric']);
  });

  await t.test('the bridge preserves literal segments in dialogue and choice translations', async () => {
    const first = await session.start([
      '@defaultLang: zh', 'Alice:', "  @zh: 前'''<b>.wait</b>'''后", "  @en: '''",
      '    **literal**', '    // text', "  '''",
      '#choice', "  + [@zh: '''[literal]'''] [@en: '''<i>literal</i>''']", '    : branch'
    ].join('\n'), 'zh', null, 'en');
    assert.deepEqual(first.payload.text.primary.segments[1], { content: '<b>.wait</b>', isLiteral: true });
    assert.deepEqual(first.payload.text.secondary.segments, [{ content: '**literal**\n// text', isLiteral: true }]);
    const menu = await session.step(first.presentationId, first.sessionId);
    const { primary, secondary } = menu.choice.options[0].text;
    assert.deepEqual(primary.segments, [{ content: '[literal]', isLiteral: true }]);
    assert.deepEqual(secondary.segments, [{ content: '<i>literal</i>', isLiteral: true }]);
  });
});
