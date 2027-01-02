const assert = require('node:assert/strict');
const test = require('node:test');
const { reader, readerWithWasm } = require('./reader-env.cjs');
const { tokenizeHtml } = require('../../src/Ktory.Reader/wwwroot/inline-text.mjs');

const value = (content, actualLanguage) => ({ content, actualLanguage, requestedLanguage: actualLanguage });
const output = (primary, secondary = null) => ({ primary, secondary });
const tag = (name, ...args) => ({ name, positionalArgs: [], namedArgs: name === 'skippable'
  ? { ...(args.length ? { enabled: args[0] } : {}), ...(args.length > 1 ? { seconds: args[1] } : {}) }
  : args.length ? { seconds: args[0] } : {} });
const inlineTag = (name, ...positionalArgs) => ({ kind: 'tag', name, positionalArgs, namedArgs: {} });
const inlineText = (content, isLiteral = false) => ({ kind: 'text', content, isLiteral });
const inlineEnd = name => ({ kind: 'endTag', name });

test('inline playback waits at entry and in order, and zero skips only automatic punctuation time', () => {
  for (const suppress of [false, true]) {
    const r = reader();
    const snapshot = beat();
    snapshot.payload.text.primary = {
      ...value('A,B', 'en'),
      segments: [inlineTag('wait', 0.2), inlineTag('wait', 0.3), inlineText('A,'),
        ...(suppress ? [inlineTag('wait', 0)] : []), inlineText('B')]
    };
    r.updateState(snapshot);
    const element = r.state.currentActiveTypingEl;
    r.tick(0.499);
    assert.equal(element.innerHTML, '');
    r.tick(0.020);
    assert.equal(element.innerHTML, 'A,');
    r.tick(0.020);
    assert.equal(element.innerHTML, suppress ? 'A,B' : 'A,');
    r.tick(0.118);
    assert.equal(element.innerHTML, 'A,B');
    assert.equal(r.state.isTyping, suppress === false);
    r.tick(0.018);
    assert.equal(r.state.isTyping, false);
  }
});

test('inline styles and ruby render in the primary and secondary languages, including on fast-forward', () => {
  const r = reader();
  const secondary = { ...value('光', 'ja'), segments: [
    inlineTag('ruby', 'ひかり'), inlineText('光'), inlineEnd('ruby')
  ] };
  const snapshot = beat(secondary);
  snapshot.payload.text.primary = { ...value('light<.wait>', 'en'), segments: [
    inlineTag('wait', 5), inlineTag('b'), inlineTag('i'), inlineText('light'), inlineEnd('i'), inlineEnd('b'),
    inlineTag('s'), inlineText('<.wait>', true), inlineEnd('s')
  ] };
  snapshot.payload.speakerName.primary.segments = [
    inlineTag('ruby', '<img>'), inlineText('Alice'), inlineEnd('ruby')
  ];
  r.updateState(snapshot);
  const active = r.state.currentActivePassageEl;
  const output = r.state.currentActiveTypingEl;
  assert.equal(output.innerHTML, '');
  assert.match(active.innerHTML, /<ruby>Alice<rt>&lt;img&gt;<\/rt><\/ruby>/);
  assert.equal(active.querySelector('.secondary-translation').querySelector('.secondary-content').innerHTML,
    '<ruby>光<rt>ひかり</rt></ruby>');
  const playback = r.state.inlinePlayback;
  r.updateState({ ...snapshot, secondaryLanguage: null, payload: { ...snapshot.payload,
    text: { primary: snapshot.payload.text.primary, secondary: null } } }, 'secondary');
  assert.equal(r.state.inlinePlayback, playback, 'a secondary-language refresh does not restart the pause');
  r.updateState({ ...snapshot, presentationEvents: [presentationEvent('fastForward')] }, 'clock');
  assert.equal(output.innerHTML, '<b><i>light</i></b><s><span class="ktory-literal">&lt;.wait&gt;</span></s>');
  assert.equal(r.state.isTyping, false);
});

test('estimated wait begins after inline printing and includes only primary-language pauses', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  await r.changeSecondaryLanguage('ja');
  await r.startSession('@defaultLang: en\n: <.wait(0.25)>light .wait\n  @ja: <.wait(30)>光');
  const lane = r.multiTrackReader.lanes.get('root');
  await r.tickRuntime(0.25);
  assert.equal(lane.state.isTyping, true);
  assert.equal(lane.state.timing.phase, 'printing');
  await r.tickRuntime(0.1);
  assert.equal(lane.state.isTyping, false);
  assert.equal(lane.state.timing.phase, 'holding');
  assert.equal(lane.state.timing.usesEstimatedWait, true);
  assert.ok(lane.state.timing.minimumHoldRemaining > 1.1 && lane.state.timing.minimumHoldRemaining <= 1.25);
});

test('raw fragments render as literal text in both languages throughout typing, reveal and refresh', () => {
  const r = reader();
  const literal = '<b>.wait &amp; 😀</b>\n  **raw**';
  const primary = { ...value(`before ${literal} after`, 'en'), segments: [
    { content: '<b>before ', isLiteral: false }, { content: literal, isLiteral: true },
    { content: ' after</b>', isLiteral: false }
  ] };
  const secondary = { ...value('<i>副语言</i>', 'zh'), segments: [{ content: '<i>副语言</i>', isLiteral: true }] };
  const snapshot = beat(secondary);
  snapshot.payload.text.primary = primary;
  r.updateState(snapshot);
  const html = '<b>before <span class="ktory-literal">&lt;b&gt;.wait &amp;amp; 😀&lt;/b&gt;\n  **raw**</span> after</b>';
  assert.equal(r.state.fullTextHtml, html);
  r.tick(0.4);
  assert.ok(!r.state.currentActiveTypingEl.innerHTML.includes('<b>.wait'));
  r.updateState({ ...snapshot, presentationEvents: [presentationEvent('fastForward')] }, 'clock');
  assert.equal(r.state.currentActiveTypingEl.innerHTML, html);
  const translated = r.state.currentActivePassageEl.querySelector('.secondary-translation').querySelector('.secondary-content');
  assert.equal(translated.innerHTML, '<span class="ktory-literal">&lt;i&gt;副语言&lt;/i&gt;</span>');
  const swapped = { ...snapshot, requestedLanguage: 'zh', payload: { ...snapshot.payload,
    text: output(secondary, primary) } };
  r.updateState(swapped, true);
  assert.equal(r.state.currentActiveTypingEl.innerHTML, '<span class="ktory-literal">&lt;i&gt;副语言&lt;/i&gt;</span>');
  assert.equal(translated.innerHTML, html);
  assert.deepEqual([...r.effects], ['stage']);
});

test('typewriter treats markup, entities and grapheme clusters as whole tokens', () => {
  const r = reader();
  const html = '<span class="ktory-literal">&lt;👩🏽‍💻🇫🇮e\u0301&amp;&#39;</span>';
  assert.deepEqual(tokenizeHtml(html), [
    '<span class="ktory-literal">', '&lt;', '👩🏽‍💻', '🇫🇮', 'e\u0301', '&amp;', '&#39;', '</span>'
  ]);
  const snapshot = beat();
  snapshot.payload.text.primary = { ...value('<👩🏽‍💻&', 'en'), segments: [inlineText('<👩🏽‍💻&', true)] };
  r.updateState(snapshot);
  assert.equal(r.state.currentActiveTypingEl.innerHTML, '<span class="ktory-literal">&lt;');
  r.tick(0.018);
  assert.equal(r.state.currentActiveTypingEl.innerHTML, '<span class="ktory-literal">&lt;👩🏽‍💻');
  r.tick(2);
  assert.equal(r.state.currentActiveTypingEl.innerHTML, '<span class="ktory-literal">&lt;👩🏽‍💻&amp;</span>');
  assert.equal(r.state.isTyping, false);
});

test('plain and tagged dialogue have the same punctuation and grapheme timing', () => {
  for (const tagged of [false, true]) {
    const r = reader();
    const snapshot = beat();
    snapshot.payload.text.primary = value('👩🏽‍💻,🇫🇮!', 'en');
    if (tagged) snapshot.payload.text.primary.segments = [
      inlineTag('b'), inlineText('👩🏽‍💻,'), inlineEnd('b'), inlineText('🇫🇮!')
    ];
    r.updateState(snapshot);
    const visible = () => r.state.currentActiveTypingEl.innerHTML.replace(/<\/?b>/g, '');
    assert.equal(visible(), '👩🏽‍💻');
    r.tick(0.018);
    assert.equal(visible(), '👩🏽‍💻,');
    r.tick(0.137);
    assert.equal(visible(), '👩🏽‍💻,');
    r.tick(0.001);
    assert.equal(visible(), '👩🏽‍💻,🇫🇮');
    r.tick(0.036);
    assert.equal(visible(), '👩🏽‍💻,🇫🇮!');
    assert.equal(r.state.isTyping, false);
  }
});
function beat(secondary = null, tags = [], secondaryName = null) {
  return {
    status: 'SuspendedAtBeat', sessionId: 'session-a', presentationId: 1,
    requestedLanguage: 'en', secondaryLanguage: secondary || secondaryName ? 'zh' : null,
    payload: { stepType: 0, tags, text: output(value('A'.repeat(100), 'en'), secondary),
      speakerName: output(value('Alice', 'en'), secondaryName) }
  };
}

test('directive preview shows typed values without turning strings into preset calls', () => {
  const r = reader();
  const snapshot = beat();
  snapshot.payload = {stepType: 1, tags: [{
    name: 'cue', positionalArgs: [{name: 'point', positionalArgs: [0, 12], namedArgs: {}}],
    namedArgs: {animation: {name: 'fade', positionalArgs: [], namedArgs: {from: 0.5, to: 1}}, label: 'fade()'},
  }]};
  r.updateState(snapshot);
  const html = r.state.currentActivePassageEl.innerHTML;
  assert.ok(html.includes('.cue(point(0, 12), animation=fade(from=0.5, to=1), label='));
  assert.match(html, /(&quot;|")fade\(\)(&quot;|")/);
});

test('secondary refresh leaves primary printing and the core fast-forward lock running without replaying effects', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  await r.startSession(`@defaultLang: en\n: ${'A'.repeat(100)} .skippable(false, 1).next(2)\n  @zh: 副语言`);
  const lane = r.multiTrackReader.lanes.get('root').state;
  await r.tickRuntime(0.3);
  const target = lane.currentActiveTypingEl;
  const partial = target.innerHTML;
  const playback = lane.inlinePlayback;
  const lock = lane.timing.fastForwardLockRemaining;
  const passage = lane.currentActivePassageEl;
  await r.changeSecondaryLanguage('zh');
  assert.equal(lane.isTyping, true);
  assert.equal(lane.timing.canClick, false);
  assert.equal(lane.inlinePlayback, playback);
  assert.equal(lane.timing.fastForwardLockRemaining, lock);
  assert.equal(target.innerHTML, partial);
  assert.equal(lane.currentActivePassageEl, passage);
  assert.equal(passage.querySelector('.secondary-translation').querySelector('.secondary-content').innerHTML, '副语言');
  await r.tickRuntime(0.8);
  assert.equal(lane.timing.canClick, true);
  assert.equal(lane.isTyping, true);
  assert.ok(target.innerHTML.length > partial.length);
  assert.deepEqual([...r.effects], ['stage']);
});

test('independently absent fields stay hidden and VS Code sanitizes secondary rich text', () => {
  const sanitized = [];
  const r = reader(null, { onState() {}, sanitizeHtml(html) { sanitized.push(html); return html.replace(/<img[^>]*>/g, ''); } });
  r.updateState(beat(value('<b>译文</b><img src=x onerror=evil()>', 'zh')));
  const block = r.state.currentActivePassageEl.querySelector('.secondary-translation');
  assert.equal(block.querySelector('.secondary-content').innerHTML, '<b>译文</b>');
  assert.equal(block.querySelector('.secondary-speaker').hidden, true);
  r.updateState(beat(null, [], value('<script>名字</script>', 'ja')), 'secondary');
  assert.equal(block.querySelector('.secondary-content').hidden, true);
  assert.equal(block.querySelector('.secondary-speaker').textContent, '<script>名字</script>');
  assert.equal(block.querySelector('.secondary-speaker').innerHTML, '');
  assert.equal(block.querySelector('.secondary-speaker').lang, 'ja');
  r.updateState(beat(), 'secondary');
  assert.equal(block.hidden, true);
  assert.ok(sanitized.some(html => html.includes('onerror')));
});

test('secondary option labels update in place, remain text, and retain the original choice token', () => {
  const r = reader();
  const menu = {
    status: 'AwaitingChoice', sessionId: 'session-a', presentationId: 1, requestedLanguage: 'en',
    choice: { presentationId: 1, options: [{ id: 'one', canSelect: true, text: output(value('Enter', 'en')) }] }
  };
  r.updateState(menu);
  const group = r.state.currentActiveChoiceEl;
  const button = group.querySelectorAll('.choice-card-btn')[0];
  menu.secondaryLanguage = 'zh';
  menu.choice.options[0].text.secondary = value('<b>进入</b>', 'zh');
  r.updateState(menu, 'secondary');
  assert.equal(r.state.currentActiveChoiceEl, group);
  assert.equal(group.querySelectorAll('.choice-card-btn')[0], button);
  assert.equal(button.disabled, false);
  assert.equal(button.querySelector('.choice-secondary').textContent, '<b>进入</b>');
  assert.equal(button.querySelector('.choice-secondary').innerHTML, '');
  menu.secondaryLanguage = 'ja';
  menu.choice.options[0].text.secondary = { ...value('入る', 'ja'), segments: [
    inlineTag('wait', 2), inlineTag('ruby', 'はい'), inlineText('入'), inlineEnd('ruby'), inlineText('る')
  ] };
  r.updateState(menu, 'secondary');
  assert.equal(group.querySelectorAll('.choice-card-btn')[0], button);
  assert.equal(button.querySelector('.choice-secondary').innerHTML, '<ruby>入<rt>はい</rt></ruby>る');
  button.events.click({ stopPropagation() {} });
  assert.deepEqual([...r.choices[0]], ['one', 1, 'session-a']);
});

test('secondary language requests use the serialized current token and discarded epochs cannot render', async () => {
  let release, request;
  const r = reader(async (method, body) => {
    request = { method, body };
    return new Promise(resolve => { release = () => resolve(beat(value('旧译文', 'zh'))); });
  });
  r.updateState(beat());
  const refresh = r.changeSecondaryLanguage('zh');
  await Promise.resolve();
  assert.equal(request.method, 'setSecondaryLanguage');
  assert.deepEqual(request.body, { locale: 'zh', sessionId: 'session-a', presentationId: 1 });
  r.newEpoch();
  release();
  await refresh;
  assert.equal(r.state.payload.text.secondary, null);
});

function presentation(event) {
  return { ...event, laneId: event.trackId, laneName: event.trackName, status: event.choice ? 2 : 1,
    requiresInput: event.isMain };
}
function clockGate(laneId, token, options = {}) {
  return { laneId, laneName: laneId, isMain: laneId === 'root',
    token: { sessionId: 'session-a', presentationId: token },
    clockName: 'song', clockId: 1, sourceName: null, position: 2, ...options };
}

test('secondary refresh preserves Main printing and auxiliary DOM without replaying effects', () => {
  const r = reader();
  const main = storyOutput(1, 'root', 'A'.repeat(200));
  const auxiliary = storyOutput(2, 'aside', 'B'.repeat(200), { payload: {
    stepType: 0, content: 'B'.repeat(200), tags: [tag('duration', 10)]
  } });
  r.updateState(storySnapshot([main, auxiliary], { activePresentations: [presentation(main)] }));
  r.tick(0.2);
  const lanes = [...r.multiTrackReader.lanes.values()];
  const playbacks = lanes.map(lane => lane.state.inlinePlayback);
  const text = lanes.map(lane => lane.state.currentActiveTypingEl.innerHTML);
  const refresh = (event, sequence, translation) => ({ ...event, sequence, kind: 'LanguageRefresh',
    payload: { ...event.payload, text: output(value(event.payload.content, 'en'), value(translation, 'zh')) } });
  r.updateState(storySnapshot([refresh(main, 3, '对白'), refresh(auxiliary, 4, '旁白')], {
    secondaryLanguage: 'zh', activePresentations: [presentation(main)]
  }), 'secondary');
  assert.deepEqual(lanes.map(lane => lane.state.inlinePlayback), playbacks);
  assert.deepEqual(lanes.map(lane => lane.state.currentActiveTypingEl.innerHTML), text);
  assert.equal(lanes[0].state.isTyping, true);
  assert.equal(lanes[1].requiresInput, false);
  assert.equal(lanes[0].state.currentActivePassageEl.querySelector('.secondary-translation').querySelector('.secondary-content').innerHTML, '对白');
  assert.equal(lanes[1].state.currentActivePassageEl.querySelector('.secondary-translation').querySelector('.secondary-content').innerHTML, '旁白');
  assert.equal(r.effects.length, 2);
});

test('restart retires auxiliary displays and retained Main choice listeners', async () => {
  let calls = 0;
  const r = reader(async () => { calls++; return storySnapshot([]); });
  r.realRouting();
  const menu = storyOutput(1, 'root', '', { payload: null,
    choice: { presentationId: 1, options: [{ id: 'one', label: 'Enter', canSelect: true }] } });
  const lyric = storyOutput(2, 'lyric', 'Lyric', { payload: {
    stepType: 0, content: 'Lyric', tags: [tag('duration', 1)]
  } });
  r.updateState(storySnapshot([menu, lyric], { activePresentations: [presentation(menu)] }));
  const button = r.multiTrackReader.lanes.get('root').state.currentActiveChoiceEl.querySelectorAll('.choice-card-btn')[0];
  r.newEpoch();
  r.multiTrackReader.reset();
  r.tick(5);
  button.events.click({ stopPropagation() {} });
  await r.flush();
  assert.equal(calls, 0);
});

test('unresolvable external sources remain waiting and clicks cannot invent progress', async () => {
  const requests = [];
  const r = reader(async (method, body) => requests.push({ method, ...body }));
  r.realRouting();
  r.updateState(storySnapshot([], { status: 'WaitingForClock',
    clocks: [{ clockId: 1, name: 'animation', sourceName: 'progress', position: null }],
    pendingClockGates: [clockGate('root', 1, { clockName: 'animation', sourceName: 'progress', position: -2 })] }));
  r.tick(20);
  r.handleAdvanceAction();
  await r.flush();
  assert.equal(requests.length, 0);
  assert.equal(r.multiTrackReader.lanes.get('root').requiresInput, false);
  assert.match(r.multiTrackReader.lanes.get('root').elements.dockStepHint.textContent, /cannot resolve source progress/);
});

test('waiting for an auxiliary with an unknown source explains the unresolved dependency', () => {
  const r = reader();
  r.updateState(storySnapshot([], { status: 'WaitingForTrack',
    clocks: [{ clockId: 1, name: 'song', sourceName: 'external.player', position: null }],
    pendingClockGates: [clockGate('lyric', 1, { sourceName: 'external.player' })] }));
  assert.match(r.el.dockStepHint.textContent, /cannot resolve source external.player/);
  assert.equal(r.multiTrackReader.lanes.get('lyric').requiresInput, false);
});

test('a burst of immediately resolved session operations yields before monopolizing the browser task', async () => {
  const r = reader();
  let count = 0;
  for (let i = 0; i < 40; i++) r.enqueueSessionOp(() => { count++; });
  for (let i = 0; i < 150; i++) await Promise.resolve();
  assert.equal(count, 32);
  r.tick(0);
  await r.flush();
  assert.equal(count, 40);
});

test('clock-only snapshots preserve a single presentation and cannot replay its audio or finish typing', () => {
  const r = reader();
  const snapshot = { ...beat(), clocks: [{ clockId: 1, name: 'intro', sourceName: null, position: 0 }] };
  r.updateState(snapshot);
  r.tick(0.2);
  const playback = r.state.inlinePlayback;
  const text = r.state.currentActiveTypingEl.innerHTML;
  r.updateState({ ...snapshot, clocks: [{ ...snapshot.clocks[0], position: 0.2 }] }, 'clock');
  assert.equal(r.state.inlinePlayback, playback);
  assert.equal(r.state.currentActiveTypingEl.innerHTML, text);
  assert.equal(r.state.isTyping, true);
  assert.deepEqual([...r.effects], ['stage']);
});

test('built-in clocks start at declaration and reset keeps identity with a fresh deadline', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  const runtime = r.window.KtoryWasm;
  await r.startSession([
    ': Clock not declared yet', '#.clock(name=intro)', ': Entered .at(2, clock=intro)',
    '#.resetClock(intro)', ': After reset .at(2, clock=intro)'
  ].join('\n'));
  await r.tickRuntime(3);
  await r.handleAdvanceAction();
  await r.tickRuntime(0.2);
  assert.equal(r.state.status, 'WaitingForClock');
  const gate = (await runtime.observe()).pendingClockGates[0];
  await r.tickRuntime(1.5);
  assert.equal(r.state.status, 'WaitingForClock');
  await r.tickRuntime(0.5);
  assert.equal(r.state.payload.content, 'Entered');
  await r.tickRuntime(0.2);
  await r.handleAdvanceAction();
  await r.tickRuntime(0.2);
  assert.equal(r.state.status, 'WaitingForClock');
  assert.equal((await runtime.observe()).pendingClockGates[0].clockId, gate.clockId);
  await r.tickRuntime(2);
  assert.equal(r.state.payload.content, 'After reset');
});

test('secondary language requests carry no clock inputs', async () => {
  const requests = [];
  const snapshot = { ...beat(), clocks: [{ clockId: 1, name: 'animation', sourceName: 'progress', position: null }] };
  const r = reader(async (method, body) => {
    requests.push({ method, ...body });
    return { ...snapshot, secondaryLanguage: 'zh' };
  });
  r.updateState(snapshot);
  await r.changeSecondaryLanguage('zh');
  assert.deepEqual(requests, [{ method: 'setSecondaryLanguage', locale: 'zh', presentationId: 1, sessionId: 'session-a' }]);
});

test('VS Code previews Main and all auxiliary outputs independently of track names', () => {
  const r = reader(undefined, { onState() {} });
  const main = storyOutput(1, 'root', 'Hello');
  const auxiliary = storyOutput(2, 'ambient', 'Song');
  r.updateState(storySnapshot([main, auxiliary], { activePresentations: [presentation(main)] }));
  assert.equal(r.multiTrackReader.lanes.size, 2);
  assert.equal(r.multiTrackReader.lanes.get('root').requiresInput, true);
  assert.equal(r.multiTrackReader.lanes.get('ambient').requiresInput, false);
  assert.equal(r.multiTrackReader.lanes.get('ambient').panel.hidden, false);
  r.updateState(storySnapshot([], { status: 'Completed' }));
  assert.equal(r.multiTrackReader.lanes.size, 2, 'end of execution does not erase either display');
  assert.equal(r.multiTrackReader.lanes.get('root').requiresInput, false);
  assert.equal(r.multiTrackReader.lanes.get('ambient').state.currentActiveTypingEl.innerHTML, 'Song');
});

test('a WebAssembly runtime signals host readiness through the shared reader', async () => {
  let ready = 0;
  const r = reader(undefined, { onRuntimeReady: () => ready++ });
  const runtime = { getSamples: () => assert.fail('Host mode must not load standalone samples') };
  r.window.__resolveKtoryWasm(runtime);
  assert.equal(await r.window.__ktoryWasmPromise, runtime);
  assert.equal(r.window.KtoryWasm, runtime);
  assert.equal(ready, 1);
});

test('Web Reader removes an ended auxiliary from its default dock on hide', () => {
  const r = reader();
  const main = storyOutput(1, 'root', 'Hello story');
  const auxiliary = storyOutput(2, 'ambient', 'Singing in the wind', { payload: {
    stepType: 0, content: 'Singing in the wind', tags: [tag('duration', 5)],
    text: output(value('Singing in the wind', 'en'), value('在风中歌唱', 'zh'))
  } });
  r.updateState(storySnapshot([main, auxiliary], { activePresentations: [presentation(main)] }));
  const lane = r.multiTrackReader.lanes.get('ambient');
  assert.equal(r.multiTrackReader.lanes.get('root').isPassive, false);
  assert.equal(lane.isPassive, true);
  assert.ok(lane.panel.classList.contains('passive-lyrics-lane'));
  assert.equal(r.multiTrackReader.lyricsDock.hidden, false);
  assert.equal(r.multiTrackReader.lyricsScrim.hidden, false);
  assert.ok(r.el.readerContainer.classList.contains('has-passive-lyrics'));
  const translation = lane.state.currentActivePassageEl.querySelector('.secondary-translation').querySelector('.secondary-content');
  assert.equal(translation.innerHTML, '在风中歌唱');
  r.updateState(storySnapshot([{ ...auxiliary, sequence: 3, kind: 'TrackEnded', payload: null }], {
    activePresentations: [presentation(main)]
  }));
  assert.equal(r.multiTrackReader.lyricsDock.hidden, false, 'an ended track can finish its display while Main is still playing');
  r.updateState(storySnapshot([], { activePresentations: [presentation(main)],
    presentationEvents: [presentationEvent('hide', auxiliary)] }), 'clock');
  assert.equal(r.multiTrackReader.lyricsDock.hidden, true);
  assert.ok(!r.el.readerContainer.classList.contains('has-passive-lyrics'));
});

test('a hidden auxiliary is released once and its panel retires when execution later ends', async () => {
  const r = reader();
  const main = storyOutput(1, 'root', 'Main');
  const aux = storyOutput(2, 'ambient', 'Song', { payload: {
    stepType: 0, content: 'Song', tags: [tag('duration', 1)]
  } });
  const base = { activePresentations: [presentation(main)] };
  const calls = [];
  r.window.KtoryWasm = { releaseOutput: async (...token) => {
    calls.push(token);
    return storySnapshot([], base);
  } };
  r.updateState(storySnapshot([main, aux], base));
  const lane = r.multiTrackReader.lanes.get('ambient');
  const hide = storySnapshot([], { ...base, presentationEvents: [presentationEvent('hide', aux)] });
  r.updateState(hide, 'clock');
  r.updateState(hide, 'clock');
  await r.flush();
  assert.deepEqual(calls, [[2, 'session-a']]);
  assert.equal(lane.panel.hidden, true);
  assert.equal(r.multiTrackReader.lanes.get('ambient'), lane);
  r.updateState(storySnapshot([{ ...aux, sequence: 3, kind: 'TrackEnded', payload: null }], base));
  assert.equal(r.multiTrackReader.lanes.has('ambient'), false);
  assert.equal(lane.panel.removed, true);
  assert.equal(r.multiTrackReader.lanes.get('root').requiresInput, true);
});

test('all auxiliary outputs are visible regardless of names while waiting on an external clock', () => {
  const r = reader();
  const main = storyOutput(1, 'root', 'Story');
  const aside = storyOutput(2, 'aside', 'Side text');
  const lyric = storyOutput(3, 'songWords', 'Current lyric');
  r.updateState(storySnapshot([main, aside, lyric], {
    activePresentations: [presentation(main)],
    clocks: [{ clockId: 1, name: 'song', sourceName: 'music.position', position: null }],
    pendingClockGates: [clockGate('songWords', 4, { sourceName: 'music.position', position: 6 })]
  }));
  for (const id of ['aside', 'songWords']) {
    const lane = r.multiTrackReader.lanes.get(id);
    assert.equal(lane.isPassive, true);
    assert.equal(lane.shouldHide, false);
    assert.equal(lane.panel.hidden, false);
    assert.equal(lane.panel.parentNode, r.multiTrackReader.lyricsDock);
    assert.equal(lane.requiresInput, false);
  }
  assert.equal(r.multiTrackReader.lanes.get('songWords').state.currentPresentationId, 3,
    'waiting execution token does not replace displayed content identity');
  assert.equal(r.multiTrackReader.lanes.get('root').panel.parentNode, r.multiTrackReader.container);
});

test('auxiliary lyrics stay visible through at intervals and retire when their replacement arrives', () => {
  const r = reader();
  const main = storyOutput(1, 'root', 'Story text');
  const first = storyOutput(2, 'lyric', '风从旧窗吹来。');
  r.updateState(storySnapshot([main, first], { activePresentations: [presentation(main)] }));
  const lane = r.multiTrackReader.lanes.get('lyric');
  const stream = lane.elements.storyStream;
  const item = stream.querySelector('.passage-item.lyrics-active');
  assert.ok(item.querySelector('.passage-prose').innerHTML.includes('风从旧窗吹来。'));
  assert.equal(item.querySelector('.typing-cursor').style.display, 'none');
  assert.equal(lane.elements.dockProgressBar.style.display, 'none');
  r.updateState(storySnapshot([], { activePresentations: [presentation(main)],
    clocks: [{ clockId: 1, name: 'song', sourceName: null, position: 1.5 }],
    pendingClockGates: [clockGate('lyric', 3)] }));
  assert.equal(stream.querySelector('.passage-item.lyrics-active'), item);
  assert.equal(item.hidden, false);
  const second = storyOutput(4, 'lyric', '灯在远岸亮起。');
  r.updateState(storySnapshot([second], { activePresentations: [presentation(main)] }));
  assert.equal(item.removed, true);
  assert.equal(item.hidden, true);
  assert.ok(stream.querySelector('.passage-item.lyrics-active').querySelector('.passage-prose').innerHTML.includes('灯在远岸亮起。'));
});

function storyOutput(sequence, trackId, content, options = {}) {
  return { sequence, kind: 'Content', sessionId: 'session-a', trackId, trackName: trackId,
    isMain: trackId === 'root', token: { sessionId: 'session-a', presentationId: sequence },
    payload: { stepType: 0, content, actualLanguage: 'en', tags: [] }, ...options };
}
function presentationEvent(kind, event = storyOutput(1, 'root', '')) {
  return { kind, token: event.token, laneId: event.trackId };
}

function storySnapshot(outputEvents, options = {}) {
  return { status: 'SuspendedAtBeat', sessionId: 'session-a', presentationId: 1,
    requestedLanguage: 'en', activePresentations: [], retainedPresentations: [], outputEvents, ...options };
}

test('Auto stays unset across UI changes, a reported file default and restart', async () => {
  const requests = [];
  const r = reader(async (method, body) => {
    requests.push({method, ...body});
    const language = method === 'start' ? body.requestedLocale : body.locale;
    return {...beat(), requestedLanguage: language ?? 'en', defaultLanguage: 'en'};
  });
  r.setupEventListeners();
  r.el.scriptInput.value = '@defaultLang: en\n: Hello';
  await r.startSession(r.el.scriptInput.value);
  assert.equal(requests[0].requestedLocale, null);
  assert.equal(r.state.defaultLocale, 'en');
  assert.equal(r.state.requestedLocale, null);
  r.changeInterfaceLanguage('ja');
  assert.equal(requests.length, 1);
  assert.equal(r.state.uiLocale, 'ja');
  await r.changeLanguage('zh');
  assert.equal(r.el.primaryLanguage.value, 'zh');
  assert.equal(r.state.uiLocale, 'ja');
  await r.changeLanguage(null);
  assert.equal(requests.at(-1).locale, null);
  assert.equal(r.el.primaryLanguage.value, '');
  r.el.btnRestartSession.events.click({ stopPropagation() {} });
  await r.flush();
  assert.equal(requests.at(-1).method, 'start');
  assert.equal(requests.at(-1).requestedLocale, null);
});

test('unknown source language stays RAW in single and multi-track displays and clock hints use UI language', () => {
  const r = reader();
  const payload = {stepType: 0, content: 'Hello', actualLanguage: null, tags: []};
  r.updateState({...beat(), payload, requestedLanguage: 'zh'});
  assert.equal(r.el.dockLocaleTag.textContent, 'RAW');
  assert.equal(r.state.currentActiveTypingEl.lang, '');
  const line = storyOutput(1, 'root', 'Hello', {payload});
  r.updateState(storySnapshot([line], {requestedLanguage: 'zh', activePresentations: [presentation(line)]}));
  assert.equal(r.el.dockLocaleTag.textContent, 'RAW');
  r.updateState(storySnapshot([], {
    status: 'WaitingForClock', requestedLanguage: null,
    pendingClockGates: [{laneId: 'root', token: line.token, sourceName: 'external', position: 5}]
  }));
  assert.match(r.el.dockStepHint.textContent, /Waiting: external/);
  r.changeInterfaceLanguage('ja');
  assert.match(r.el.dockStepHint.textContent, /external.*解釈/);
});

test('ordered language refresh distinguishes primary and secondary changes during printing and holding', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  await r.changeSecondaryLanguage('zh');
  await r.startSession([
    '@defaultLang: en', ': one two three four five six seven .wait.next(4)',
    '  @zh: 歌词', '  @ja: 歌詞'
  ].join('\n'));
  const lane = r.multiTrackReader.lanes.get('root').state;
  const playback = lane.inlinePlayback;
  assert.ok(playback?.running);
  await r.changeSecondaryLanguage('ja');
  assert.equal(lane.inlinePlayback, playback);
  assert.equal(lane.isTyping, true);
  const secondary = lane.currentActivePassageEl.querySelector('.secondary-translation').querySelector('.secondary-content');
  assert.equal(secondary.innerHTML, '歌詞');

  await r.handleAdvanceAction();
  await r.flush();
  await r.tickRuntime(0.5);
  const before = lane.timing;
  assert.equal(before.phase, 'holding');
  await r.changeSecondaryLanguage('zh');
  assert.deepEqual(lane.timing, before);
  await r.changeLanguage('ja');
  assert.equal(lane.currentActiveTypingEl.innerHTML, '歌詞');
  const after = lane.timing;
  assert.ok(after.minimumHoldRemaining < before.minimumHoldRemaining, 'shorter primary text reduces the estimated hold');
  assert.equal(after.autoAdvanceRemaining, before.autoAdvanceRemaining, 'fixed next keeps elapsed seconds');
  assert.deepEqual(Array.from(r.effects), ['stage']);
});

test('VS Code preview does not start the standalone stage', () => {
  const r = reader(undefined, { sanitizeHtml: value => value });
  const main = storyOutput(1, 'root', 'Main');
  r.updateState(storySnapshot([main], { activePresentations: [presentation(main)] }));
  assert.equal(r.effects.length, 0);
});

test('Web completion waits for every timed display, then clears the stage and offers replay', async () => {
  const completed = storySnapshot([], { status: 'Completed', requestedLanguage: 'ja' });
  const requests = [];
  const r = reader(async (method, body) => {
    requests.push({ method, ...body });
    if (method === 'printed' || method === 'releaseOutput') return;
    const next = method === 'start'
      ? storySnapshot([{ ...first, sessionId: 'session-b', token: { sessionId: 'session-b', presentationId: 1 } }], {
        sessionId: 'session-b', requestedLanguage: body.requestedLocale
      })
      : { ...completed, requestedLanguage: body.locale, retainedPresentations: [presentation(first)] };
    return next;
  });
  r.setupEventListeners();
  const first = storyOutput(1, 'root', 'First', { payload: {
    stepType: 0, content: 'First', tags: [
      { name: 'portrait', positionalArgs: ['hakumei', 'left'], namedArgs: {} },
      { name: 'portrait', positionalArgs: ['phos', 'right'], namedArgs: {} }
    ]
  } });
  const lyric = storyOutput(2, 'lyric', 'Song', { payload: {
    stepType: 0, content: 'Song', tags: [tag('duration', 8)]
  } });
  const aside = storyOutput(3, 'aside', 'Aside', { payload: {
    stepType: 0, content: 'Aside', tags: [tag('duration', 2)]
  } });
  const { storyStream, storyCompletedBanner: banner, storyCompletedTitle: title, btnReplayStory: replay,
    readerViewport: viewport } = r.el;
  r.updateState(storySnapshot([first], { activePresentations: [presentation(first)] }));
  r.updateState({ ...completed, outputEvents: [lyric, aside], hasPendingDisplayLifetime: true });
  const lyricLane = r.multiTrackReader.lanes.get('lyric');
  const lyricPassage = lyricLane.state.currentActivePassageEl;
  const asidePassage = r.multiTrackReader.lanes.get('aside').state.currentActivePassageEl;
  assert.equal(r.state.status, 'Completed');
  assert.equal(lyricLane.state.currentActiveTypingEl.innerHTML, 'Song');
  assert.equal(lyricPassage.hidden, false);
  assert.equal(banner.hidden, true);
  assert.deepEqual(Array.from(r.stageResets), []);
  r.updateState({ ...completed, hasPendingDisplayLifetime: true,
    presentationEvents: [presentationEvent('hide', aside)] }, 'clock');
  assert.equal(asidePassage.hidden, true);
  assert.equal(lyricPassage.hidden, false);
  assert.equal(banner.hidden, true);
  const effects = r.effects.length;
  r.updateState({ ...completed, requestedLanguage: 'zh', hasPendingDisplayLifetime: true, outputEvents: [
    { ...lyric, sequence: 4, kind: 'LanguageRefresh', payload: { ...lyric.payload, content: '歌' } }
  ] }, true);
  assert.equal(lyricLane.state.currentActiveTypingEl.innerHTML, '歌');
  assert.equal(r.effects.length, effects);
  assert.equal(lyricPassage.hidden, false);
  assert.equal(storyStream.children.length, 1, 'untimed Main remains on stage while the lyric is active');
  assert.equal(r.multiTrackReader.lyricsDock.hidden, false);
  assert.equal(banner.hidden, true);
  r.updateState({ ...completed, presentationEvents: [presentationEvent('hide', lyric)] }, 'clock');
  assert.equal(lyricPassage.hidden, true);
  assert.equal(storyStream.children.length, 0);
  assert.equal(r.multiTrackReader.lyricsDock.hidden, true);
  assert.equal(banner.hidden, true);
  assert.deepEqual(Array.from(r.stageResets), [1.5]);
  r.tick(0.39);
  assert.equal(banner.hidden, true);
  r.tick(0.01);
  assert.equal(banner.hidden, false);
  assert.equal(title.textContent, 'The End', 'interface language is independent of script output');
  for (const [locale, heading, button] of [
    ['zh-Hans', '演出结束', '重新开始'], ['ja-JP', '終演', '最初から'], ['fr', 'The End', 'Restart']
  ]) {
    r.changeInterfaceLanguage(locale);
    assert.equal(title.textContent, heading);
    assert.equal(replay.textContent, `↺ ${button}`);
    await r.changeLanguage(locale === 'fr' ? null : 'fr');
    assert.equal(title.textContent, heading, 'story preference leaves the UI language alone');
    assert.equal(banner.hidden, false);
    assert.equal(storyStream.children.length, 0, 'retained outputs remain cleared');
  }

  const beforeInput = requests.length;
  viewport.events.click({ target: { closest: () => null } });
  for (const key of ['Space', 'Enter']) r.pressKey(key);
  await r.flush();
  assert.equal(requests.length, beforeInput);
  r.el.scriptInput.value = ': First';
  const restarted = replay.events.click({ stopPropagation() {} });
  assert.equal(banner.hidden, true);
  await restarted;
  assert.equal(requests.at(-1).method, 'start');
  assert.equal(r.multiTrackReader.lanes.get('root').state.payload.content, 'First');
  assert.deepEqual(Array.from(r.stageResets), [1.5, 0]);

  r.updateState({ ...completed, sessionId: 'session-b' });
  r.tick(0.4);
  assert.equal(banner.hidden, false);
  r.state.samples = { replacement: ': Replacement' };
  r.el.sampleSelect.value = 'replacement';
  r.el.sampleSelect.events.change();
  assert.equal(banner.hidden, true);
});

for (const cancel of ['restart', 'sample selection', 'error']) {
  test(`Web completion cannot show an old banner after ${cancel} during a display lifetime`, async () => {
    const replacement = { ...storyOutput(1, 'root', 'Replacement'), sessionId: 'session-b',
      token: { sessionId: 'session-b', presentationId: 1 } };
    const r = reader(async () => storySnapshot([replacement], {
      sessionId: 'session-b', activePresentations: [presentation(replacement)]
    }));
    r.setupEventListeners();
    const lyric = storyOutput(1, 'lyric', 'Song', { payload: {
      stepType: 0, content: 'Song', tags: [tag('duration', 2)]
    } });
    const completed = storySnapshot([lyric], { status: 'Completed', hasPendingDisplayLifetime: true });
    r.updateState(completed);
    r.tick(1);
    assert.equal(r.multiTrackReader.lanes.get('lyric').state.currentActivePassageEl.hidden, false);
    if (cancel === 'restart') {
      r.el.scriptInput.value = ': Replacement';
      r.pressKey('KeyR');
      await r.flush();
      assert.equal(r.multiTrackReader.lanes.get('root').state.payload.content, 'Replacement');
    } else if (cancel === 'sample selection') {
      r.state.samples = { replacement: ': Replacement' };
      r.el.sampleSelect.value = 'replacement';
      r.el.sampleSelect.events.change();
      // An in-flight language refresh must not rearm the canceled completion.
      r.updateState({ ...completed, requestedLanguage: 'zh', outputEvents: [] }, true);
    } else {
      r.updateState({ ...completed, status: 'Error', outputEvents: [] });
    }
    r.tick(2);
    assert.equal(r.el.storyCompletedBanner.hidden, true);
    assert.equal(r.el.readerViewport.classList.contains('story-ended'), false);
    if (cancel === 'restart') {
      assert.equal(r.multiTrackReader.lanes.get('root').state.currentActiveTypingEl.innerHTML, 'Replacement');
    }
  });
}

test('completion lets a locked typewriter finish before starting its core display lifetime', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  const runtime = r.window.KtoryWasm;
  await r.startSession(`: ${'A'.repeat(100)} .duration(1).skippable(false)`);
  const lane = r.multiTrackReader.lanes.get('root').state;
  const passage = lane.currentActivePassageEl;
  const { currentPresentationId, currentSessionId } = lane;
  r.updateState(await runtime.step(currentPresentationId, currentSessionId));
  assert.equal(r.state.status, 'Completed');
  assert.equal(lane.isTyping, true);
  await r.tickRuntime(1.9);
  assert.equal(lane.isTyping, false);
  assert.equal(passage.hidden, false);
  assert.equal(r.el.storyCompletedBanner.hidden, true);
  await r.tickRuntime(0.8);
  assert.equal(passage.hidden, false);
  await r.tickRuntime(0.2);
  assert.equal(passage.hidden, true);
  assert.equal(r.el.storyStream.children.length, 0);
  await r.tickRuntime(0.4);
  assert.equal(r.el.storyCompletedBanner.hidden, false);
});

test('legacy Web completion stays hidden after an error or a replacement during the exit animation', async () => {
  const first = beat();
  const completed = { ...first, status: 'Completed' };
  const r = reader(async () => ({ ...first, sessionId: 'replacement' }));
  r.updateState(first);
  r.updateState(completed);
  r.updateState({ ...completed, status: 'Error' });
  r.tick(0.6);
  assert.equal(r.el.storyCompletedBanner.hidden, true);

  r.updateState(first);
  r.updateState(completed);
  r.tick(0.4);
  assert.equal(r.el.storyCompletedBanner.hidden, false);
  r.updateState({ ...completed, status: 'Error' });
  assert.equal(r.el.storyCompletedBanner.hidden, true);

  r.updateState(first);
  r.updateState(completed);
  const replacement = r.startSession(': Replacement');
  assert.equal(r.el.storyCompletedBanner.hidden, true);
  await replacement;
  r.tick(0.6);
  assert.equal(r.el.storyCompletedBanner.hidden, true);
});

test('embedded preview retains the final auxiliary lyric after track and session execution end', () => {
  const r = reader(undefined, {});
  const lyric = storyOutput(1, 'lyric', 'Last line', { payload: {
    stepType: 0, content: 'Last line', actualLanguage: 'en', tags: [tag('duration', 2), tag('next', 0)]
  } });
  r.updateState(storySnapshot([lyric,
    { ...lyric, sequence: 2, kind: 'TrackEnded', payload: null },
    { ...lyric, sequence: 3, kind: 'SessionEnded', payload: null }
  ], { status: 'Completed' }));
  const lane = r.multiTrackReader.lanes.get('lyric');
  const passage = lane.state.currentActivePassageEl;
  assert.equal(lane.state.currentActiveTypingEl.innerHTML, 'Last line');
  assert.equal(passage.hidden, false);
  assert.equal(lane.requiresInput, false);
  r.updateState(storySnapshot([], { status: 'Completed',
    presentationEvents: [presentationEvent('hide', lyric)] }), 'clock');
  assert.equal(passage.hidden, true);
});

test('auxiliary waiting preserves current content identity and ignores a superseded hide event', () => {
  const r = reader();
  const first = storyOutput(1, 'lyric', 'A', { payload: {
    stepType: 0, content: 'A', tags: [tag('wait', 20), tag('next', 0), tag('duration', 3)]
  } });
  r.updateState(storySnapshot([first], { pendingClockGates: [{
    laneId: 'lyric', laneName: 'lyric', isMain: false, clockId: 1, clockName: 'song', sourceName: 'progress', position: 6,
    token: { sessionId: 'session-a', presentationId: 2 }
  }] }));
  const lane = r.multiTrackReader.lanes.get('lyric');
  assert.equal(lane.state.currentPresentationId, 1, 'gate does not replace the content token');
  assert.equal(lane.requiresInput, false);
  r.tick(1);
  r.updateState(storySnapshot([storyOutput(3, 'lyric', 'B')]));
  const replacement = lane.state.currentActivePassageEl;
  r.updateState(storySnapshot([], { presentationEvents: [presentationEvent('hide', first)] }), 'clock');
  assert.equal(replacement.hidden, false, 'A duration cannot hide B');
  assert.equal(lane.state.currentActiveTypingEl.innerHTML, 'B');
});

test('empty Main input retires its preceding active sentence and takes a fresh input token', async () => {
  const requests = [];
  const r = reader((method, body) => {
    if (method === 'click') requests.push(body);
  });
  r.updateState(storySnapshot([storyOutput(1, 'root', 'Keep me')]));
  r.tick(1);
  const lane = r.multiTrackReader.lanes.get('root');
  const passage = lane.state.currentActivePassageEl;
  const empty = storyOutput(2, 'root', '');
  r.updateState(storySnapshot([empty], { activePresentations: [{ ...empty, laneId: 'root', status: 1, requiresInput: true }] }));
  assert.equal(lane.state.currentActivePassageEl, null);
  assert.equal(lane.state.currentActiveTypingEl, null);
  assert.ok(passage.classList.contains('sentence-history'));
  assert.equal(lane.state.currentPresentationId, 2);
  assert.equal(lane.state.isTyping, false);
  await r.handleAdvanceAction();
  await r.flush();
  assert.deepEqual(requests, [{ presentationId: 2, sessionId: 'session-a' }]);
});

test('language refresh of a completed auxiliary preserves its display identity without replaying effects', () => {
  const r = reader();
  const first = storyOutput(1, 'lyric', 'Song', { payload: { stepType: 0, content: 'Song', tags: [tag('duration', 2)] } });
  r.updateState(storySnapshot([first, { ...first, sequence: 2, kind: 'TrackEnded', payload: null }]));
  const lane = r.multiTrackReader.lanes.get('lyric');
  r.tick(1);
  const effects = r.effects.length;
  r.updateState(storySnapshot([{ ...first, sequence: 3, kind: 'LanguageRefresh', payload: {
    ...first.payload, content: '歌', actualLanguage: 'zh'
  } }], { requestedLanguage: 'zh' }), true);
  assert.equal(lane.state.currentActiveTypingEl.innerHTML, '歌');
  assert.equal(lane.state.executionEnded, true);
  assert.equal(r.effects.length, effects);
  r.updateState(storySnapshot([], { presentationEvents: [presentationEvent('hide', first)] }), 'clock');
  assert.equal(lane.state.currentActivePassageEl.hidden, true);
});

test('output delivery is idempotent and VS Code renders auxiliaries alongside Main', () => {
  const r = reader(undefined, { sanitizeHtml: value => value });
  const snapshot = storySnapshot([storyOutput(1, 'root', 'Main'), storyOutput(2, 'lyric', 'Aux')]);
  r.updateState(snapshot);
  const effects = r.effects.length;
  r.updateState(snapshot);
  assert.equal(r.effects.length, effects);
  assert.equal(r.multiTrackReader.lanes.size, 2);
  assert.equal(r.multiTrackReader.lanes.get('lyric').state.currentActiveTypingEl.innerHTML, 'Aux');
});

for (const kind of ['empty', 'directive', 'choice']) {
  test(`${kind} content retires the preceding sentence and its duration and translation identity`, () => {
    const r = reader();
    const text = storyOutput(1, 'root', 'Keep', { payload: {
      stepType: 0, content: 'Keep', text: output(value('Keep', 'en'), value('保留', 'zh')),
      tags: [tag('duration', 3)]
    } });
    r.updateState(storySnapshot([text]));
    r.tick(1);
    const lane = r.multiTrackReader.lanes.get('root');
    const passage = lane.state.currentActivePassageEl;
    const replacement = storyOutput(2, 'root', '', kind === 'directive'
      ? { payload: { stepType: 1, content: '', tags: [] } }
      : kind === 'choice' ? { payload: null, choice: { presentationId: 2, options: [] } } : {});
    r.updateState(storySnapshot([replacement], { activePresentations: [presentation(replacement)] }));
    const replacementPassage = lane.state.currentActivePassageEl;
    if (kind === 'directive') assert.ok(replacementPassage.classList.contains('passage-directive'));
    else assert.equal(replacementPassage, null);
    assert.ok(passage.classList.contains('sentence-history'));
    r.updateState(storySnapshot([{ ...text, sequence: 3, kind: 'LanguageRefresh', payload: {
      ...text.payload, text: output(value('Retired', 'en'), value('残して', 'ja'))
    } }], { activePresentations: [presentation(replacement)] }), 'secondary');
    assert.equal(passage.querySelector('.secondary-translation').querySelector('.secondary-content').innerHTML, '保留');
    r.updateState(storySnapshot([], { activePresentations: [presentation(replacement)],
      presentationEvents: [presentationEvent('hide', text)] }), 'clock');
    assert.equal(passage.hidden, false, 'a stale hide does not affect history');
    assert.equal(lane.state.currentActivePassageEl, replacementPassage);
  });
}

for (const nextState of ['clock', 'completed']) {
  test(`a retained display survives language refresh in ${nextState} until the core hides it`, () => {
    const r = reader(undefined, nextState === 'completed' ? {} : undefined);
    const text = storyOutput(1, 'root', 'Keep', { payload: {
      stepType: 0, content: 'Keep', tags: [tag('duration', 3)]
    } });
    r.updateState(storySnapshot([text], { activePresentations: [presentation(text)] }));
    const lane = r.multiTrackReader.lanes.get('root');
    const passage = lane.state.currentActivePassageEl;
    const options = nextState === 'clock'
        ? { status: 'WaitingForClock', pendingClockGates: [clockGate('root', 2, { sourceName: 'animation' })] }
        : { status: 'Completed' };
    r.updateState(storySnapshot([], { ...options, hasPendingDisplayLifetime: true }));
    r.updateState(storySnapshot([{ ...text, sequence: 3, kind: 'LanguageRefresh', payload: {
      ...text.payload, text: output(value('Keep', 'en'), value('保留', 'zh'))
    } }], { ...options, secondaryLanguage: 'zh', hasPendingDisplayLifetime: true }), 'secondary');
    assert.equal(passage.querySelector('.secondary-translation').querySelector('.secondary-content').innerHTML, '保留');
    assert.equal(passage.hidden, false);
    r.updateState(storySnapshot([], { ...options, presentationEvents: [presentationEvent('hide', text)] }), 'clock');
    assert.equal(passage.hidden, true);
  });
}

for (const clockName of ['song', null]) {
  test(`music position releases ${clockName ?? 'anonymous'} clock using its actual source`, async t => {
    const r = await readerWithWasm(t);
    if (!r) return;
    const declaration = clockName ? 'name=song, source=music.position' : 'source=music.position';
    const cue = clockName ? '6, clock=song' : '6';
    const runtime = r.window.KtoryWasm;
    await r.startSession(`#.clock(${declaration})\n: Released .at(${cue})`);
    await r.tickRuntime(5);
    assert.equal(r.state.status, 'WaitingForClock');
    assert.equal((await runtime.observe()).clocks[0].position, null);
    const audio = { readyState: 1, currentTime: 4, paused: true, error: null };
    r.setMusicPlayer(audio);
    await r.tickRuntime(1);
    assert.equal((await runtime.observe()).clocks[0].position, 4, 'a paused player does not advance with wall time');
    assert.equal(r.state.status, 'WaitingForClock');
    audio.currentTime = 2;
    await r.tickRuntime(0.1);
    assert.equal((await runtime.observe()).clocks[0].position, 2, 'backward seeks update the clock');
    audio.currentTime = 6.25;
    await r.tickRuntime(0.1);
    assert.equal(r.multiTrackReader.lanes.get('root').state.payload.content, 'Released');
  });
}

test('loading and failed BGM players clear the old source position', async t => {
  const r = await readerWithWasm(t);
  if (!r) return;
  const runtime = r.window.KtoryWasm;
  await r.startSession('#.clock(name=song, source=music.position)\n: Waiting .at(99, clock=song)');
  const audio = { readyState: 1, currentTime: 12, error: null };
  for (const unavailable of [null, { ...audio, readyState: 0 }, { ...audio, error: {} }]) {
    r.setMusicPlayer(audio);
    await r.tickRuntime(0.15);
    assert.equal((await runtime.observe()).clocks[0].position, 12);
    r.setMusicPlayer(unavailable);
    await r.tickRuntime(0.15);
    assert.equal((await runtime.observe()).clocks[0].position, null);
    assert.equal(r.state.status, 'WaitingForClock');
  }
});

test('standalone reader sanitizes primary and secondary rich text while preserving safe inline markup', () => {
  const r = reader();
  assert.equal(r.window.ktoryReaderHost, undefined);
  const primary = {
    ...value('Hello world', 'en'),
    segments: [
      { content: '<b>Bold</b> <i>Italic</i> <ruby>光<rt>ひかり</rt></ruby> ', isLiteral: false },
      { content: '<span data-ktory-xss-marker="injected" onclick="evil()">world</span>', isLiteral: false },
      { content: '<img src=x onerror=evil()><script>alert(1)</script><svg onload=evil()><script>bad()</script></svg>', isLiteral: false },
      { content: '<b>literal</b>', isLiteral: true }
    ]
  };
  const secondary = value('こんにちは <span data-ktory-xss-secondary="injected" style="color:red">世界</span><iframe src="https://evil.example">x</iframe>', 'ja');
  const snapshot = beat(secondary);
  snapshot.payload.text.primary = primary;
  r.updateState(snapshot);

  const expectedPrimary = '<b>Bold</b> <i>Italic</i> <ruby>光<rt>ひかり</rt></ruby> <span>world</span><span class="ktory-literal">&lt;b&gt;literal&lt;/b&gt;</span>';
  assert.equal(r.state.fullTextHtml, expectedPrimary);

  // Mid-typewriter and revealText must never emit unsanitized attributes or executable elements.
  r.tick(0.5);
  assert.doesNotMatch(r.state.currentActiveTypingEl.innerHTML, /data-ktory-xss|onclick|onerror|<script|<img|<svg/i);
  r.updateState({ ...snapshot, presentationEvents: [presentationEvent('fastForward')] }, 'clock');
  assert.equal(r.state.currentActiveTypingEl.innerHTML, expectedPrimary);

  const secondaryEl = r.state.currentActivePassageEl.querySelector('.secondary-translation').querySelector('.secondary-content');
  assert.equal(secondaryEl.innerHTML, 'こんにちは <span>世界</span>');
  assert.doesNotMatch(secondaryEl.innerHTML, /data-ktory-xss-secondary|style=|<iframe/i);
});

