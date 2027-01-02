const assert = require('node:assert/strict');
const fs = require('node:fs/promises');
const path = require('node:path');
const test = require('node:test');
const { pathToFileURL } = require('node:url');

const site = path.resolve(__dirname, '../../artifacts/reader/wwwroot');
const fullWasmPath = process.env.KTORY_TEST_FULL_WASM;
const wasmPath = fullWasmPath || path.join(site, 'ktory_wasm.wasm');
const gluePath = path.join(site, 'ktory-wasm.js');
const samplesPath = path.join(site, 'samples.json');

test(`Rust ${fullWasmPath ? 'full' : 'Reader-only'} WASM sessions, clocks and lint`, async t => {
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
  const optionalMethod = fullWasmPath ? 'function' : 'undefined';
  assert.equal(typeof runtime.lintWithProjectDeclarations, optionalMethod);
  assert.equal(typeof runtime.createLintSession, optionalMethod);
  assert.equal(typeof session.refreshDialogue, optionalMethod);
  assert.equal(typeof session.exportSnapshot, optionalMethod);
  assert.equal(typeof session.restoreSnapshot, optionalMethod);
  assert.equal(typeof session.startProject, optionalMethod);
  assert.equal(typeof runtime.inspectProject, optionalMethod);

  await t.test('parameterized values survive delivery and stay inside their parent tag', async () => {
    const value = { name: 'fade', positionalArgs: [], namedArgs: { from: 0.5, to: 1 } };
    const cue = { name: 'cue', positionalArgs: [
      { name: 'point', positionalArgs: [1, 2], namedArgs: { label: 'a,b)' } }
    ], namedArgs: { animation: value, literal: 'fade()' } };
    const source = '@speaker saki: zh="祥子"\n  .cue(point(1, 2, label="a,b)"), animation=fade(from=0.5, to=1), literal="fade()")\nsaki: Hi\nsaki: Bye .cue(empty())';
    const first = await other.start(source);
    assert.deepEqual(first.payload.tags, [cue]);
    assert.deepEqual(first.deliveryEvents.flatMap(e => e.tags || []), [cue]);
    const next = await other.step(first.presentationId, first.sessionId);
    assert.deepEqual(next.payload.tags, [{name:'cue', positionalArgs:[{name:'empty', positionalArgs:[], namedArgs:{}}], namedArgs:{}}]);
    const declarations = { tags: { cue: { params: [{ name: 'animation', type: 'parameterized' }] } } };
    assert.deepEqual(runtime.lintWithDeclarations('#.cue(animation=fade())', declarations).scriptDiagnostics, []);
    assert.ok(runtime.lintWithDeclarations('#.cue(animation="fade()")', declarations).scriptDiagnostics.length);
  });

  await t.test('portraitEnter carries only the resolved portrait, without dispatching speaker defaults', async () => {
    const source = '@speaker saki: zh="祥子"\n  .portrait(Saki, left).playSe(test)\n#.portraitEnter(speaker=saki, animation=slide(from=bottom))\nsaki: Hi';
    const first = await other.start(source);
    const enter = first.deliveryEvents.flatMap(e => e.tags || []).find(t => t.name === 'portraitEnter');
    assert.deepEqual(enter.speakerPortrait, {name: 'portrait', positionalArgs: ['Saki', 'left'], namedArgs: {}});
    assert.deepEqual(enter.namedArgs.animation, {name: 'slide', positionalArgs: [], namedArgs: {from: 'bottom'}});
    assert.deepEqual(first.payload.tags.map(t => t.name), ['portraitEnter']);
  });

  await t.test('an omitted baseline and cleared request survive changes and full observations', async () => {
    const source = '@speaker saki: zh="祥子"\nsaki: Hello\n  @ja: こんにちは';
    const first = await other.start(source);
    assert.equal(first.defaultLanguage, null);
    assert.equal(first.requestedLanguage, null);
    assert.equal(first.payload.text.primary.actualLanguage, null);
    assert.equal(first.payload.text.primary.requestedLanguage, null);
    assert.equal(first.payload.speakerName.primary.actualLanguage, 'zh');
    assert.equal(first.payload.speakerName.primary.content, '祥子');
    const translated = await other.setLanguage('ja', first.presentationId, first.sessionId);
    assert.equal(translated.requestedLanguage, 'ja');
    assert.equal(translated.payload.content, 'こんにちは');
    const original = await other.setLanguage(null, translated.presentationId, translated.sessionId);
    assert.equal(original.requestedLanguage, null);
    assert.equal(original.payload.content, 'Hello');
    assert.equal(original.payload.actualLanguage, null);
    assert.equal((await other.observe()).requestedLanguage, null);
    if (fullWasmPath) {
      const {snapshot} = await other.exportSnapshot();
      await other.setLanguage('ja', original.presentationId, original.sessionId);
      // Snapshots restore the position using the host's current preference.
      assert.equal((await other.restoreSnapshot(snapshot)).payload.content, 'こんにちは');
      await other.start(source, null);
      const restored = await other.restoreSnapshot(snapshot);
      assert.equal(restored.requestedLanguage, null);
      assert.equal(restored.payload.content, 'Hello');
    }
  });

  await t.test('callStackDepth follows Main while a background call is waiting', async () => {
    let state = await other.start([
      '#.clock(name=timer)', '#.track(source=Side)',
      ': Start', '=> Outer', ': Back',
      '=== Outer ===', '  => Inner', '  : Outer', '  -> return',
      '=== Inner ===', '  : Inner', '  -> return',
      '=== Side ===', '  => Hold',
      '=== Hold ===', '  : Waiting .at(5, clock=timer)', '  -> return'
    ].join('\n'));
    assert.equal(state.pendingClockGates.length, 1);
    assert.equal(state.callStackDepth, 0);
    for (const [text, depth] of [['Inner', 2], ['Outer', 1], ['Back', 0]]) {
      state = await other.step(state.presentationId, state.sessionId);
      assert.equal(state.payload.content, text);
      assert.equal(state.callStackDepth, depth);
    }
  });

  if (fullWasmPath) await t.test('project startup, navigation, and snapshot use source paths', async () => {
    const files = new Map([
      ['_project.ktr', '@entry: main.ktr\n@defaultLang: en\n@speaker actor: en="Actor"'],
      ['main.ktr', ': Start\n=> chapter/scene.ktr#shop\n: Returned'],
      ['chapter/scene.ktr', '=== shop ===\n  actor: Inside\n  -> return'],
    ]);
    const inspected = runtime.inspectProject(files, 'main.ktr');
    assert.deepEqual(inspected.diagnostics, []);
    assert.deepEqual(inspected.definitions, [
      {line: 2, target: 'chapter/scene.ktr#shop', filePath: 'chapter/scene.ktr', targetLine: 1},
    ]);
    const opening = await other.startProject(files);
    const inside = await other.step(opening.presentationId, opening.sessionId);
    assert.equal(inside.payload.filePath, 'chapter/scene.ktr');
    assert.equal(inside.payload.speaker, 'Actor');
    const saved = await other.exportSnapshot();
    assert.match(saved.snapshot, /"filePath":"chapter\/scene.ktr"/);
    const loaded = await other.restoreSnapshot(saved.snapshot);
    assert.equal(loaded.scriptChanged, false);
    assert.equal(loaded.callStackDepth, 1);
    const returned = await other.step(loaded.presentationId, loaded.sessionId);
    assert.equal(returned.payload.content, 'Returned');
    assert.equal(returned.payload.filePath, 'main.ktr');
    assert.equal(returned.callStackDepth, 0);
  });

  await t.test('stage receives actual dispatches in order, independent of history and refresh', async () => {
    const { stageDeliveries } = await import(pathToFileURL(path.join(site, 'web-stage/stage-deliveries.js')));
    const actions = state => Array.from(stageDeliveries(state)).flatMap(item =>
      item.reset ? ['reset:' + item.reset.sourceName] : item.tags.map(t => t.positionalArgs[0]));
    const first = await other.start('#.playSe(a).clock().playSe(b)\n: Next');
    assert.deepEqual(actions(first), ['a', 'b']);
    assert.equal(Array.from(stageDeliveries(first)).length, 1);
    assert.deepEqual(actions(await other.setLanguage('ja', first.presentationId, first.sessionId)), []);
    assert.deepEqual(actions(await other.observe()), []);
    if (fullWasmPath) {
      const { snapshot } = await other.exportSnapshot();
      assert.deepEqual(actions(await other.restoreSnapshot(snapshot)), []);
    }
    const mixed = await other.start('#.playSe(before).track(source=Aside).await.playSe(after)\n: Main\n' +
      '=== Aside ===\n  : Aux .playSe(side)\n  -> end');
    assert.deepEqual(actions(mixed), ['before', 'side', 'after']);
    assert.deepEqual(mixed.deliveryEvents.filter(item => item.outputIndex !== undefined)
      .map(item => mixed.outputEvents[item.outputIndex].isMain), [false, true]);
    const paused = await other.start('#.clock(name=t)\n#.playSe(before).track(source=Aside).await.playSe(after)\n: Main\n' +
      '=== Aside ===\n  : Aux .at(1, clock=t).playSe(side)\n  -> end');
    assert.equal(paused.status, 'WaitingForTrack');
    assert.deepEqual(actions(paused), ['before']);
    const resumed = await other.advanceClocks(1, paused.sessionId);
    const sounds = Array.from(stageDeliveries(resumed)).flatMap(item => item.tags)
      .filter(tag => tag.name === 'playSe').map(tag => tag.positionalArgs[0]);
    assert.deepEqual(sounds, ['side', 'after']);
    const reset = await other.start('#.clock(name=m,source=music.position)\n#.playSe(a).resetClock(m).playSe(b)\n: Next');
    assert.deepEqual(actions(reset), ['a', 'reset:music.position', 'b']);
    const parts = Array.from(stageDeliveries(reset));
    assert.ok(parts[0].partial && !parts[2].partial);
    const line = await other.start(': Hi .clock(name=m,source=music.position).portrait(a).resetClock(m).portrait(b,right)');
    assert.deepEqual(Array.from(stageDeliveries(line)).map(x => x.continuing), [false, undefined, true]);
    assert.equal(parts[0].event, parts[2].event);
    const ids = Array.from({length: 55}, (_, i) => 'fx' + i);
    const burst = await other.start('#.' + ids.map(id => 'playSe(' + id + ')').join('.clock().') + '\n: Next');
    assert.deepEqual(actions(burst), ids);
    assert.equal(burst.recentLaneTags.length, 50);
    assert.deepEqual(burst.recentTags.map(t => t.positionalArgs[0]), ids.slice(-50));
    const menu = await other.start('#choice\n  + [go] .playSe(option)\n    #if true .playSe(branch)\n      : OK .playSe(line)');
    assert.deepEqual(actions(await other.choice(menu.choice.options[0].id, menu.presentationId, menu.sessionId)),
      ['option', 'branch', 'line']);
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
  const snapshot = fullWasmPath ? (await session.exportSnapshot()).snapshot : null;
  const waiting = await session.choice(menu.choice.options[0].id, menu.presentationId, sessionId, 0,
    { 'music.position': 0 });
  assert.equal(waiting.status, 'WaitingForClock');
  assert.equal(waiting.pendingClockGates[0].position, 2);

  await session.reportClockPosition('music.position', 1, sessionId);
  const unchanged = await session.advanceClocks(0, sessionId);
  assert.equal(unchanged.pendingClockGates[0].clockPosition, 1);
  const cue = await session.advanceClocks(0, sessionId, { 'music.position': 2 });
  assert.equal(cue.payload.content, 'Continue');
  let continued = cue;
  if (fullWasmPath) {
    assert.equal(typeof snapshot, 'string');
    const restored = await session.restoreSnapshot(snapshot);
    assert.equal(restored.scriptChanged, false);
    assert.equal(restored.status, 'AwaitingChoice');
    assert.equal((await session.choice(restored.choice.options[0].id, restored.presentationId, restored.sessionId))
      .status, 'WaitingForClock');
    continued = await session.reportClockPosition('music.position', 2, restored.sessionId, 0,
      { 'music.position': 1 });
    assert.equal(continued.payload.content, 'Continue');
  }
  const ending = await session.step(continued.presentationId, continued.sessionId, 0);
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
  assert.deepEqual(Object.keys(catalog), ['磷光', '灯塔的钥匙 / The Lighthouse Key / 灯台の鍵']);
  assert.equal(catalog['灯塔的钥匙 / The Lighthouse Key / 灯台の鍵'],
    await fs.readFile(path.resolve(__dirname, '../../samples/inline-conditions.ktr'), 'utf8'));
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
  await t.test('Phosphorescence plays all 66 beats in each language', async () => {
    for (const locale of ['zh', 'en', 'ja']) {
      let state = await browserApi.start(bundled, locale);
      let beats = 0;
      let ruby = false;
      for (; state.status === 'SuspendedAtBeat' && beats <= 66; beats++) {
        const primary = state.payload.text.primary;
        if (primary.content) assert.equal(primary.actualLanguage, locale);
        ruby ||= primary.segments?.some(segment => segment.kind === 'tag' && segment.name === 'ruby') ?? false;
        state = await browserApi.step(state.presentationId, state.sessionId);
      }
      assert.equal(beats, 66);
      assert.equal(state.status, 'Completed');
      assert.equal(ruby, locale === 'ja');
    }
  });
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
  await t.test('the packaged stage preserves player exports and tag definitions', async () => {
    const source = path.resolve(__dirname, '../../packages/ktory-web-player');
    const stage = path.join(site, 'web-stage');
    const scripts = (await fs.readdir(source)).filter(name => /^stage-.*\.js$/.test(name));
    for (const name of scripts) {
      const original = await import(pathToFileURL(path.join(source, name)));
      const packaged = await import(pathToFileURL(path.join(stage, name)));
      assert.deepEqual(Object.keys(packaged), Object.keys(original), name);
    }
    const tags = async dir => JSON.parse(await fs.readFile(path.join(dir, 'standard_tags.json'), 'utf8'));
    assert.deepEqual(await tags(stage), await tags(source));
  });
  await t.test('Reader checks the same tag signatures the bundled stage accepts', async () => {
    const stage = JSON.parse(await fs.readFile(path.join(site, 'web-stage/standard_tags.json')));
    const tags = JSON.parse(declarations).tags;
    assert.equal(stage.length, 27);
    assert.deepEqual(Object.keys(tags).sort(), stage.map(tag => tag.name).sort());
    const signature = ({ name, type, required = false, positional = false }) =>
      [name, type, required, positional];
    for (const { name, params = [] } of stage) {
      assert.deepEqual((tags[name].params ?? []).map(signature), params.map(signature), name);
      const args = params.filter(p => p.positional).map(p =>
        p.type === 'number' ? 1 : p.type === 'boolean' ? false : JSON.stringify(p.enum?.[0] ?? 'asset'));
      assert.deepEqual(await browserApi.lintSample(`#.${name}(${args.join(',')})`), [], name);
    }
    for (const [source, code] of [
      ['#.hideUi(unknown=0)', 'KTR_W008'], ['#.pauseBgm(1)', 'KTR_W009'],
      ['#.playSe()', 'KTR_W010'], ['#.playSe(1)', 'KTR_W011'], ['#.playSe(a,id=b)', 'KTR_W012'],
    ]) assert.deepEqual((await browserApi.lintSample(source)).map(x => x.code), [code], source);
    assert.deepEqual(await browserApi.lintSample('@tagCheck: off\n#.playSe(1)'), []);
  });
  if (fullWasmPath) {
    assert.deepEqual(runtime.lintWithProjectDeclarations(undeclared, { 'ktory.tags.json': declarations }).scriptDiagnostics,
      lintSample);

    await t.test('incremental lint sessions preserve diagnostic spans and isolate documents', () => {
      const first = runtime.createLintSession();
      const second = runtime.createLintSession();
      try {
        const file = 'ktory.tags.json';
        const project = { [file]: '{"tags":{}}' };
        const source = ['-> Scene', '=== Scene ===', '  旧文 .stageCue', '  : Ending'];
        const fullLint = files => runtime.lintWithProjectDeclarations(source.join('\r\n'), files).scriptDiagnostics;
        assert.deepEqual(first.reset(source.join('\r\n'), project), { diagnostics: fullLint(project), incremental: false });
        assert.deepEqual(second.reset(': Other document').diagnostics, []);

        source[2] = '  修改😀后的对白 .stageCue';
        const edit = first.editLine(2, source[2]);
        assert.deepEqual(edit, { diagnostics: fullLint(project), incremental: true });
        assert.equal(edit.diagnostics[0].code, 'KTR_W007');

        const refreshed = { [file]: '{"tags":{"stageCue":{"openArgs":true}}}' };
        assert.deepEqual(first.reset(source.join('\r\n'), refreshed), { diagnostics: [], incremental: false });
        assert.deepEqual(second.editLine(0, ': Still separate'), { diagnostics: [], incremental: true });
        source[3] = '  -> Missing';
        assert.deepEqual(first.editLine(3, source[3]), { diagnostics: fullLint(refreshed), incremental: false });
        first.dispose();
        assert.throws(() => first.editLine(2, 'new'), { code: 'DISPOSED' });
      } finally {
        first.dispose();
        second.dispose();
      }
    });
  }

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
    assert.deepEqual(first.payload.text.primary.segments[1], { kind: 'text', content: '<b>.wait</b>', isLiteral: true });
    assert.deepEqual(first.payload.text.secondary.segments, [{ kind: 'text', content: '**literal**\n// text', isLiteral: true }]);
    const menu = await session.step(first.presentationId, first.sessionId);
    const { primary, secondary } = menu.choice.options[0].text;
    assert.deepEqual(primary.segments, [{ kind: 'text', content: '[literal]', isLiteral: true }]);
    assert.deepEqual(secondary.segments, [{ kind: 'text', content: '<i>literal</i>', isLiteral: true }]);
  });

  await t.test('the bridge keeps inline pause arguments in independent localized streams', async () => {
    const first = await session.start([
      '@defaultLang: zh',
      '@speaker alice: zh=艾<.wait(0)>丽丝 | en=Alice',
      'alice: <.wait(0.25)>你好',
      '  @en: Hello<.wait(seconds=0.5)> there',
      '#choice',
      '  + [Go<.wait(0)> now]',
      '    : branch'
    ].join('\n'), 'zh', null, 'en');
    const text = (content) => ({ kind: 'text', content, isLiteral: false });
    const wait = (positionalArgs, namedArgs = {}) => ({ kind: 'tag', name: 'wait', positionalArgs, namedArgs });
    assert.equal(first.payload.content, '你好');
    assert.deepEqual(first.payload.text.primary.segments, [wait([0.25]), text('你好')]);
    assert.deepEqual(first.payload.text.secondary.segments, [text('Hello'), wait([], { seconds: 0.5 }), text(' there')]);
    assert.equal(first.payload.speaker, '艾丽丝');
    assert.deepEqual(first.payload.speakerName.primary.segments, [text('艾'), wait([0]), text('丽丝')]);
    assert.equal(first.payload.speakerName.secondary.segments, null);
    const menu = await session.step(first.presentationId, first.sessionId);
    const option = menu.choice.options[0];
    assert.equal(option.label, 'Go now');
    assert.deepEqual(option.text.primary.segments, [text('Go'), wait([0]), text(' now')]);
  });

  await t.test(fullWasmPath ? 'state ownership and prose reload preserve the branch' : 'each public state is independently owned', async () => {
    const packets = [];
    const preview = runtime.createSession(packet => packets.push(packet));
    try {
      const source = '#choice\n  * [分支]\n    : 初稿 .cue\n      @en: draft\n    : 结束';
      const menu = await preview.start(source, 'zh', null, 'en');
      const id = menu.choice.options[0].id;
      const first = await preview.choice(id, menu.presentationId, menu.sessionId);
      const saved = fullWasmPath ? (await preview.exportSnapshot()).snapshot : null;
      assert.deepEqual(packets.flatMap(p => p.changes.visitedAdded), [id]);
      assert.deepEqual(menu.visitedItems, []);
      first.visitedItems.pop();
      first.recentTags[0].name = 'mutated';
      first.retainedPresentations[0].payload.content = 'mutated';
      const observed = await preview.observe();
      assert.deepEqual(observed.visitedItems, [id]);
      assert.equal(observed.recentTags[0].name, 'cue');
      assert.equal(observed.retainedPresentations[0].payload.content, '初稿');
      if (!fullWasmPath) return;
      const updated = source.replace('初稿', '定稿😀');
      const revised = await preview.refreshDialogue(updated);
      assert.equal(revised.payload.content, '定稿😀');
      assert.equal(revised.payload.text.secondary.content, 'draft');
      assert.equal(revised.sessionId, first.sessionId);
      assert.equal(revised.presentationId, first.presentationId);
      assert.deepEqual(revised.visitedItems, [id]);
      assert.deepEqual(revised.recentTags, observed.recentTags);
      assert.ok(revised.outputEvents.some(event => event.kind === 1));
      assert.ok(revised.outputEvents.every(event => event.kind === 1));
      assert.equal(await preview.refreshDialogue(updated.replace('.cue', '.other')), null);
      assert.equal(await preview.refreshDialogue(updated.replace('* [分支]', '+ [分支]')), null);
      assert.equal((await preview.observe()).payload.content, '定稿😀');
      const restored = await preview.restoreSnapshot(saved);
      assert.equal(restored.scriptChanged, true);
      assert.equal(restored.payload.content, '定稿😀');
      assert.deepEqual(restored.visitedItems, [id]);
    } finally { preview.dispose(); }
  });

  await t.test('release removes just the hidden output and preserves ordered retained observations', async () => {
    const tracks = 64;
    const source = (': 下一句\n#.track(source=Aside).await\n').repeat(tracks) +
      ': 完\n-> end\n=== Aside ===\n  : 旁白 .duration(0.01)';
    let view = await other.start(source);
    for (let i = 0; i < tracks; i++) {
      const next = await other.step(view.presentationId, view.sessionId);
      const track = next.outputEvents.find(e => !e.isMain && e.payload);
      assert.ok(track);
      const before = next.retainedPresentations;
      assert.equal(before.length, 2);
      const stale = await other.releaseOutput(track.token.presentationId, 'expired-session');
      assert.deepEqual(stale.retainedPresentations, before);
      view = await other.releaseOutput(track.token.presentationId, next.sessionId);
      assert.equal(view.retainedPresentations.length, 1);
      assert.equal(view.retainedPresentations[0].isMain, true);
      assert.deepEqual(view.outputEvents, []);
      assert.equal(before.length, 2);
    }
    const updated = await other.setLanguage('ja', view.presentationId, view.sessionId);
    assert.equal(updated.retainedPresentations.length, 1);
    if (fullWasmPath) {
      const saved = await other.exportSnapshot();
      assert.equal((await other.restoreSnapshot(saved.snapshot)).retainedPresentations.length, 1);
    }
  });

  await t.test('createSession defaults to mutable isolated snapshots and supports opt-in frozenViews', async () => {
    const mutableSession = runtime.createSession();
    const frozenSession = runtime.createSession({ frozenViews: true });
    const readerSession = await createReaderWasm(wasm, new URL(`data:application/json;base64,${samples.toString('base64')}`));
    try {
      // Two-line story: default createSession() preserves mutable arrays and objects.
      const twoLine = await mutableSession.start(': Line one\n: Line two');
      assert.deepEqual(twoLine.recentTags.splice(0), []);
      assert.deepEqual(twoLine.clocks.splice(0), []);
      assert.equal(Object.isFrozen(twoLine.payload), false);

      // Story with tags and clocks: mutations stay isolated across turns.
      const richSource = '#.clock(name=timer)\n: First .cue\n: Second';
      const turn1 = await mutableSession.start(richSource);
      assert.equal(turn1.recentTags.length, 1);
      assert.equal(turn1.clocks.length, 1);
      turn1.recentTags.splice(0);
      turn1.clocks.splice(0);
      turn1.payload.text.primary.content = 'Mutated';
      turn1.activePresentations.splice(0);
      turn1.visitedItems.push('fake');
      assert.deepEqual(turn1.recentTags, []);
      assert.deepEqual(turn1.clocks, []);

      const observed = await mutableSession.observe();
      assert.equal(observed.recentTags.length, 1);
      assert.equal(observed.recentTags[0].name, 'cue');
      assert.equal(observed.clocks.length, 1);
      assert.equal(observed.clocks[0].name, 'timer');
      assert.equal(observed.payload.text.primary.content, 'First');
      assert.equal(observed.activePresentations.length, 1);
      assert.deepEqual(observed.visitedItems, []);

      const turn2 = await mutableSession.step(observed.presentationId, observed.sessionId);
      assert.equal(turn2.payload.content, 'Second');
      assert.equal(turn2.clocks.length, 1);
      assert.equal(turn1.payload.text.primary.content, 'Mutated');

      // Opt-in frozenViews: deeply frozen cached fields and reference reuse across idle ticks.
      const f1 = await frozenSession.start(richSource);
      assert.equal(Object.isFrozen(f1.payload), true);
      assert.equal(Object.isFrozen(f1.payload.text.primary), true);
      assert.equal(Object.isFrozen(f1.recentTags), true);
      assert.equal(Object.isFrozen(f1.recentTags[0]), true);
      assert.equal(Object.isFrozen(f1.clocks), true);
      assert.equal(Object.isFrozen(f1.clocks[0]), true);
      assert.equal(Object.isFrozen(f1.activePresentations), true);
      assert.equal(Object.isFrozen(f1.activePresentations[0]), true);
      assert.equal(Object.isFrozen(f1.visitedItems), true);
      assert.throws(() => f1.recentTags.splice(0), TypeError);
      assert.throws(() => f1.clocks.splice(0), TypeError);
      assert.throws(() => { 'use strict'; f1.payload.text.primary.content = 'x'; }, TypeError);

      const f2 = await frozenSession.tick(0, f1.sessionId);
      assert.equal(f2.payload, f1.payload);
      assert.equal(f2.recentTags, f1.recentTags);
      assert.equal(f2.clocks, f1.clocks);
      assert.equal(f2.activePresentations[0].payload, f1.payload);

      // Reader factory opts into frozen views internally.
      const r1 = await readerSession.start(': Reader line 1\n: Reader line 2');
      assert.equal(Object.isFrozen(r1.recentTags), true);
      assert.equal(Object.isFrozen(r1.clocks), true);
      assert.equal(Object.isFrozen(r1.payload), true);
    } finally {
      mutableSession.dispose();
      frozenSession.dispose();
      readerSession.dispose();
    }
  });
});
