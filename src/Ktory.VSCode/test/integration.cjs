const vscode = require('vscode');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const { publisher, name } = require('../package.json');
const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));

exports.run = async () => {
  const extension = vscode.extensions.getExtension(`${publisher}.${name}`);
  assert.ok(extension, 'Extension discovered');
  const api = await extension.activate();
  const source = `@defaultLang: zh
主角:
  @zh: 开场。
  @en: Opening.
  .sfx("bell")
#choice
  * [进入]
    主角:
      @zh: 分支第一拍。
      @en: First branch.
    主角: 分支第二拍。
-> end
=== Aside ===
  主角: 独立入口。
`;
  const document = await vscode.workspace.openTextDocument({ language: 'ktory', content: source });
  await vscode.window.showTextDocument(document);
  await vscode.commands.executeCommand('ktory.openPreview', document.uri);

  const waitFor = async (predicate, label, allowError = false) => {
    const end = Date.now() + 65000;
    while (Date.now() < end) {
      if (predicate(api.lastEvent)) return api.lastEvent;
      if (!allowError && api.lastEvent?.type === 'error') throw new Error(`${label}: ${api.lastEvent.message}`);
      await sleep(50);
    }
    throw new Error(`${label}: timed out; last event = ${JSON.stringify(api.lastEvent)}`);
  };
  const action = data => api.panel.webview.postMessage({ type: 'action', revision: api.lastEvent.revision,
    sessionId: api.lastEvent.snapshot?.sessionId, presentationId: api.lastEvent.snapshot?.presentationId, ...data });
  const mainIsHolding = event => event?.snapshot?.activePresentations?.some(
    presentation => presentation.isMain && presentation.timing?.phase === 'holding');
  // The first click can finish typing. Both clicks target the displayed beat.
  const advanceBeat = async ({ sessionId, presentationId }) => {
    const input = { action: 'advance', sessionId, presentationId };
    await action(input);
    await action(input);
  };
  await waitFor(e => e?.snapshot?.payload?.content, 'offline WASM boot');
  await action({ action: 'language', locale: 'zh' });
  const first = await waitFor(e => e?.snapshot?.payload?.content === '开场。', 'first beat in explicit primary language');
  assert.equal(first.version, document.version);
  assert.equal(first.snapshot.recentTags.length, 1);
  await action({ action: 'language', locale: 'en' });
  const translated = await waitFor(e => e?.snapshot?.payload?.content === 'Opening.', 'hot language switch');
  assert.equal(translated.snapshot.presentationId, first.snapshot.presentationId);
  assert.equal(translated.snapshot.recentTags.length, 1, 'language refresh does not replay tags');

  await advanceBeat(translated.snapshot);
  const choice = await waitFor(e => e?.snapshot?.status === 'AwaitingChoice', 'choice boundary');
  const choiceAction = { action: 'choice', id: choice.snapshot.choice.options[0].id,
    sessionId: choice.snapshot.sessionId, presentationId: choice.snapshot.presentationId };
  await action(choiceAction);
  await action(choiceAction);
  const branch = await waitFor(e => e?.snapshot?.payload?.content === 'First branch.', 'choice first beat');
  await sleep(450);
  assert.equal(api.lastEvent.snapshot.presentationId, branch.snapshot.presentationId, 'duplicate choice does not skip first beat');
  await advanceBeat(branch.snapshot);
  const fallback = await waitFor(e => e?.snapshot?.payload?.content === '分支第二拍。', 'next branch beat');
  assert.equal(fallback.snapshot.payload.actualLanguage, 'zh');
  assert.equal(fallback.snapshot.payload.requestedLanguage, 'en');

  const edit = async text => {
    const change = new vscode.WorkspaceEdit();
    change.replace(document.uri, new vscode.Range(document.positionAt(0), document.positionAt(document.getText().length)), text);
    assert.ok(await vscode.workspace.applyEdit(change));
  };
  await edit(source.replace('分支第二拍。', '分支第二拍已修改。'));
  await vscode.commands.executeCommand('ktory.reloadPreview');
  const revised = await waitFor(e => e?.snapshot?.payload?.content === '分支第二拍已修改。', 'reload dialogue in place');
  assert.equal(revised.snapshot.sessionId, fallback.snapshot.sessionId);
  assert.equal(revised.snapshot.presentationId, fallback.snapshot.presentationId);
  assert.deepEqual(revised.snapshot.visitedItems, fallback.snapshot.visitedItems);
  assert.deepEqual(revised.snapshot.recentTags, fallback.snapshot.recentTags);
  assert.equal(revised.snapshot.requestedLanguage, 'en');
  await api.panel.webview.postMessage({ type: 'resync' });
  const resynced = await waitFor(e => e !== revised && e?.snapshot?.presentationId === revised.snapshot.presentationId && mainIsHolding(e),
    'resynchronize preview without advancing');
  assert.deepEqual(resynced.snapshot.visitedItems, revised.snapshot.visitedItems);
  await edit('主角: 未保存的新内容。');
  await sleep(100);
  assert.equal(api.lastEvent, resynced, 'editing does not silently restart the preview');
  await vscode.commands.executeCommand('ktory.reloadPreview');
  const reloaded = await waitFor(e => e?.snapshot?.payload?.content === '未保存的新内容。' && mainIsHolding(e),
    'reload unsaved buffer and finish typing');
  assert.equal(reloaded.version, document.version);
  await api.panel.webview.postMessage({ type: 'action', revision: choice.revision, ...choiceAction });
  await sleep(100);
  assert.equal(api.lastEvent, reloaded, 'old-session input is ignored');

  const beforeRestart = api.lastEvent;
  await action({ action: 'restart' });
  const restarted = await waitFor(e => e?.snapshot?.sessionId && e.snapshot.sessionId !== beforeRestart.snapshot.sessionId && mainIsHolding(e),
    'new session identity after typing');
  await action({ action: 'advance', sessionId: beforeRestart.snapshot.sessionId,
    presentationId: beforeRestart.snapshot.presentationId });
  await sleep(100);
  assert.equal(api.lastEvent, restarted, 'old-session input is ignored even within the same document revision');

  await edit('@speaker alice: ja="アリス"\nalice:\n  @fr: Bonjour');
  await vscode.commands.executeCommand('ktory.reloadPreview');
  const missing = await waitFor(e => e?.snapshot?.payload?.content === 'Bonjour', 'third-language fallback');
  assert.equal(missing.snapshot.payload.actualLanguage, 'fr');
  assert.equal(missing.snapshot.payload.speakerActualLanguage, 'ja');
  assert.equal(missing.snapshot.diagnostics.filter(item => item.kind === 256).length, 2);

  await edit('@speaker alice: zh="Alice"\n  .emotion(normal).voice(soft)\nalice: first .emotion(happy)\nalice: second');
  await vscode.commands.executeCommand('ktory.reloadPreview');
  const defaultFirst = await waitFor(e => e?.snapshot?.payload?.content === 'first', 'speaker local override');
  assert.equal(defaultFirst.snapshot.payload.tags.find(tag => tag.name === 'emotion').positionalArgs[0], 'happy');
  assert.equal(defaultFirst.snapshot.requestedLanguage, 'en');
  await action({ action: 'language', locale: null });
  const automatic = await waitFor(e => e?.snapshot?.requestedLanguage === null, 'clear the language preference');
  assert.equal(automatic.snapshot.defaultLanguage, null);
  assert.equal(automatic.snapshot.payload.actualLanguage, null);
  assert.equal(automatic.snapshot.payload.speakerActualLanguage, 'zh');
  await vscode.commands.executeCommand('ktory.reloadPreview');
  const reopened = await waitFor(e => e?.snapshot?.sessionId && e.snapshot.sessionId !== automatic.snapshot.sessionId,
    'reload with automatic language');
  assert.equal(reopened.snapshot.requestedLanguage, null);
  await action({ action: 'language', locale: 'en' });
  const explicit = await waitFor(e => e?.snapshot?.requestedLanguage === 'en', 'restore the explicit preference');
  await advanceBeat(explicit.snapshot);
  const defaultSecond = await waitFor(e => e?.snapshot?.payload?.content === 'second', 'speaker default restored');
  assert.equal(defaultSecond.snapshot.payload.tags.find(tag => tag.name === 'emotion').positionalArgs[0], 'normal');

  await edit('-> 塔顶\n=== 塔顶 ===\n  => テーマ\n  : 已抵达。\n  -> end\n=== テーマ ===\n  -> return');
  await api.linter.runLint(document);
  assert.deepEqual(vscode.languages.getDiagnostics(document.uri).filter(item => item.source === 'Ktory'), []);
  await vscode.commands.executeCommand('ktory.reloadPreview');
  await waitFor(e => e?.snapshot?.payload?.content === '已抵达。', 'Unicode section jump and call');

  await edit(`@defaultLang: zh
#.clock(name="song")
#.track(source="Lyrics", name="lyric")
:
  @zh: 同时对白。
  @en: Parallel dialogue.
#choice
  + [继续]
    : 分支首拍。
#.awaitTrack(name="lyric")
: joined
=== Lyrics ===
  :
    @zh: 同时歌词。
    @en: Parallel lyric.
    .at(value=.25, clock="song").duration(seconds=20)
`);
  await vscode.commands.executeCommand('ktory.reloadPreview');
  const parallel = await waitFor(e => e?.snapshot?.retainedPresentations?.some(p => !p.isMain && p.payload),
    'auxiliary output and built-in clock gate');
  assert.equal(parallel.snapshot.status, 'SuspendedAtBeat');
  assert.equal(parallel.snapshot.activePresentations.length, 1, 'only Main owns active input');
  assert.equal(parallel.snapshot.pendingClockGates.length, 0);
  const dialogueLane = parallel.snapshot.activePresentations[0];
  const lyricLane = parallel.snapshot.retainedPresentations.find(lane => !lane.isMain);
  await action({ action: 'secondary-language', locale: 'zh' });
  const bilingual = await waitFor(e => e?.snapshot?.secondaryLanguage === 'zh', 'retained auxiliary secondary translation');
  assert.deepEqual(bilingual.snapshot.activePresentations.map(lane => lane.token), parallel.snapshot.activePresentations.map(lane => lane.token));
  assert.equal(bilingual.snapshot.retainedPresentations.find(lane => !lane.isMain).payload.text.secondary.content, '同时歌词。');
  assert.equal(bilingual.snapshot.recentLaneTags.length, parallel.snapshot.recentLaneTags.length, 'secondary does not replay effects');
  await advanceBeat(dialogueLane.token);
  const parallelMenu = await waitFor(e => e?.snapshot?.activePresentations?.some(lane => lane.choice), 'targeted Main input');
  const menuLane = parallelMenu.snapshot.activePresentations.find(lane => lane.choice);
  await action({ action: 'choice', ...menuLane.token, id: menuLane.choice.options[0].id });
  const parallelBranch = await waitFor(e => e?.snapshot?.activePresentations?.some(lane => lane.payload?.content === '分支首拍。'), 'Main choice first beat');
  assert.deepEqual(parallelBranch.snapshot.retainedPresentations.find(lane => !lane.isMain).token, lyricLane.token, 'Main input cannot advance auxiliary display');
  await action({ action: 'secondary-language', locale: null });
  await waitFor(e => e?.snapshot?.secondaryLanguage === null, 'disable secondary translation');

  await edit(`#.track(source="Init").await
#.defaultClock(name="initialized")
: initialized after await
=== Init ===
  #.clock(name="initialized")
`);
  await vscode.commands.executeCommand('ktory.reloadPreview');
  const initialized = await waitFor(e => e?.snapshot?.payload?.content === 'initialized after await', 'anonymous track await initializes before Main continues');
  assert.equal(initialized.snapshot.clocks.some(clock => clock.name === 'initialized'), true);
  assert.equal(initialized.snapshot.recentTags.some(tag => tag.name === 'await'), false, 'await sugar stays inside Core');

  await edit(`: clock intro
#.clock(name="scene")
: one .at(value=.5, clock="scene")
#.resetClock(name="scene")
: two .at(value=.5, clock="scene")
#.resetClock(name="scene")
: three .at(value=.5, clock="scene")
`);
  await vscode.commands.executeCommand('ktory.reloadPreview');
  const prelude = await waitFor(e => e?.snapshot?.payload?.content === 'clock intro', 'clock declaration prelude');
  await sleep(900); // A later declaration must not inherit time spent reading the prelude.
  await advanceBeat(prelude.snapshot);
  const declared = await waitFor(e => e?.snapshot?.pendingClockGates?.some(gate => gate.clockName === 'scene'), 'late explicit clock declaration');
  const sceneClock = declared.snapshot.clocks.find(clock => clock.name === 'scene');
  // The preview can tick while the extension host polls for this snapshot.
  const beforeGate = clock => clock.position >= 0 && clock.position < 0.5;
  assert.ok(beforeGate(sceneClock), 'a new clock does not inherit time spent reading the prelude');
  assert.equal(declared.snapshot.recentTags.some(tag => tag.name === 'clock'), false, 'clock operations stay inside Core');
  const firstGate = await waitFor(e => e?.snapshot?.payload?.content === 'one', 'declared clock releases its gate');
  await advanceBeat(firstGate.snapshot);
  const redeclared = await waitFor(e => e?.snapshot?.pendingClockGates?.some(gate => gate.clockName === 'scene'), 'explicit reset restarts clock time');
  const nextClock = redeclared.snapshot.clocks.find(clock => clock.name === 'scene');
  assert.equal(nextClock.clockId, sceneClock.clockId);
  assert.ok(beforeGate(nextClock), 'an explicit reset restarts clock time');
  const secondGate = await waitFor(e => e?.snapshot?.payload?.content === 'two', 'redeclared clock releases its gate');
  await advanceBeat(secondGate.snapshot);
  const reset = await waitFor(e => e?.snapshot?.pendingClockGates?.some(gate => gate.clockName === 'scene'), 'explicit clock reset');
  assert.equal(reset.snapshot.clocks.find(clock => clock.name === 'scene').clockId, nextClock.clockId);
  assert.ok(beforeGate(reset.snapshot.clocks.find(clock => clock.name === 'scene')));
  await waitFor(e => e?.snapshot?.payload?.content === 'three', 'reset clock releases its gate');

  await edit(`@defaultLang: zh
Alice:
  @zh: '''
    <b>.wait & **literal**</b>
    // @fr: literal too
  '''
  @en: <.b>Normal</.b> with '''<i>.next</i>'''.
  .effect
`);
  await vscode.commands.executeCommand('ktory.reloadPreview');
  await waitFor(e => e?.snapshot?.payload?.text?.primary?.segments?.some(piece => piece.isLiteral), 'raw text in real WASM');
  await action({ action: 'language', locale: 'zh' });
  const raw = await waitFor(e => e?.snapshot?.payload?.actualLanguage === 'zh' &&
    e.snapshot.payload.text.primary.segments?.some(piece => piece.isLiteral), 'multiline raw text in explicit primary language');
  assert.equal(raw.snapshot.payload.content, '<b>.wait & **literal**</b>\n// @fr: literal too');
  assert.deepEqual(raw.snapshot.recentTags.map(tag => tag.name), ['effect']);
  await action({ action: 'secondary-language', locale: 'en' });
  const rawBilingual = await waitFor(e => e?.snapshot?.payload?.text?.secondary?.segments?.some(piece => piece.isLiteral), 'raw secondary fragments');
  const rawPieces = rawBilingual.snapshot.payload.text.secondary.segments;
  assert.equal(rawPieces[0].name, 'b');
  assert.equal(rawPieces.find(piece => piece.isLiteral).content, '<i>.next</i>');
  await action({ action: 'language', locale: 'en' });
  const rawEnglish = await waitFor(e => e?.snapshot?.payload?.actualLanguage === 'en', 'raw primary language refresh');
  assert.equal(rawEnglish.snapshot.presentationId, raw.snapshot.presentationId);
  assert.equal(rawEnglish.snapshot.recentTags.length, 1, 'raw language refresh does not replay tags');

  await edit(fs.readFileSync(path.resolve(__dirname, '../../../samples/inline-conditions.ktr'), 'utf8'));
  await vscode.commands.executeCommand('ktory.reloadPreview');
  await waitFor(e => e?.version === document.version && e?.snapshot?.payload?.text?.primary?.segments?.some(piece => piece.name === 'wait'),
    'inline pauses through the offline WASM');
  await action({ action: 'language', locale: 'ja' });
  const annotated = await waitFor(e => e?.snapshot?.payload?.actualLanguage === 'ja' &&
    e.snapshot.payload.text.primary.segments?.some(piece => piece.name === 'ruby'), 'annotated Japanese preview');
  const segments = annotated.snapshot.payload.text.primary.segments;
  assert.deepEqual(segments.filter(piece => piece.name === 'wait').map(piece => piece.positionalArgs[0]), [0.2, 0, 0.3]);
  await advanceBeat(annotated.snapshot);
  const keyBranch = await waitFor(e => e?.snapshot?.payload?.content === '鍵は手の中にある。', 'first branch in permissive preview mode');
  await advanceBeat(keyBranch.snapshot);
  const guardedMenu = await waitFor(e => e?.snapshot?.status === 'AwaitingChoice' &&
    e.snapshot.choice.options[0].text.primary.segments?.some(piece => piece.name === 'ruby'), 'conditional menu with annotated label');
  assert.equal(guardedMenu.snapshot.choice.options.length, 2);
  await action({ action: 'choice', id: guardedMenu.snapshot.choice.options[0].id });
  await waitFor(e => e?.snapshot?.payload?.content === '扉が開いた。', 'conditional option first beat');

  await edit(String.raw`: \<b>literal\</b> <.b>styled</.b>`);
  await vscode.commands.executeCommand('ktory.reloadPreview');
  const escaped = await waitFor(e => e?.version === document.version &&
    e?.snapshot?.payload?.content === '<b>literal</b> styled', 'escaped native markup in the preview');
  const inlinePieces = escaped.snapshot.payload.text.primary.segments;
  assert.equal(inlinePieces.filter(piece => piece.isLiteral).map(piece => piece.content).join(''), '<<');
  assert.equal(inlinePieces.filter(piece => piece.kind === 'tag' && piece.name === 'b').length, 1);

  await edit('? {ready} : **Open**');
  const applySyntaxFix = async code => {
    await api.linter.runLint(document);
    const diagnostic = api.diagnostics.get(document.uri).find(item => item.code === code);
    assert.ok(diagnostic, `diagnostic ${code}`);
    const actions = await vscode.commands.executeCommand('vscode.executeCodeActionProvider', document.uri, diagnostic.range,
      vscode.CodeActionKind.QuickFix.value);
    const fix = actions.find(action => action.edit?.has(document.uri));
    assert.ok(fix, `quick fix for ${code}: ${actions.map(action => action.title).join(', ')}`);
    assert.ok(await vscode.workspace.applyEdit(fix.edit));
  };
  await applySyntaxFix('KTR_E015');
  await applySyntaxFix('KTR_E014');
  assert.equal(document.getText(), '#if ready\n  : <.b>Open</.b>');

  await edit('? {first} : **Open**\n? {ready} #choice\n  * [_Leave_]\n  .loop');
  await api.linter.runLint(document);
  const menuGuard = api.diagnostics.get(document.uri).find(item => item.code === 'KTR_E015' && item.range.start.line === 1);
  assert.ok(menuGuard, 'guard diagnostics include the second guard');
  const menuActions = await vscode.commands.executeCommand('vscode.executeCodeActionProvider', document.uri, menuGuard.range,
    vscode.CodeActionKind.QuickFix.value);
  const menuWarning = 'Menu tags will also run when the condition is false.';
  assert.ok(menuActions.find(action => action.title.startsWith('Update Ktory syntax') && action.title.includes(menuWarning)));
  const all = menuActions.find(action => action.title.startsWith('Rewrite all legacy Ktory syntax'));
  assert.ok(all?.edit?.has(document.uri) && all.title.includes(menuWarning));
  assert.ok(await vscode.workspace.applyEdit(all.edit));
  assert.equal(document.getText(), '#if first\n  : <.b>Open</.b>\n#choice\n  #if ready\n    * [<.i>Leave</.i>]\n  .loop');
  await api.linter.runLint(document);
  assert.deepEqual(api.diagnostics.get(document.uri), []);

  await edit(": before\nAlice: '''unclosed");
  await vscode.commands.executeCommand('ktory.reloadPreview');
  await waitFor(e => e?.type === 'error' && /Unterminated raw text fence/.test(e.message), 'raw fence diagnostic', true);
  await waitFor(() => api.diagnostics.get(document.uri)?.length === 1, 'raw editor diagnostic', true);
  assert.equal(api.diagnostics.get(document.uri)[0].range.start.line, 1);

  await edit('-> Missing');
  await vscode.commands.executeCommand('ktory.reloadPreview');
  await waitFor(e => e?.type === 'error' && e.version === document.version, 'parse error', true);
  await waitFor(() => api.diagnostics.get(document.uri)?.length === 1, 'editor diagnostic', true);
  assert.equal(api.diagnostics.get(document.uri)[0].range.start.line, 0);
  await action({ action: 'advance' });
  await sleep(100);
  assert.equal(api.lastEvent.type, 'error', 'failed reload cannot resume the old story');
  await edit('主角: 修复完成。');
  await vscode.commands.executeCommand('ktory.reloadPreview');
  await waitFor(e => e?.snapshot?.payload?.content === '修复完成。', 'recover after error', true);
  assert.equal(api.diagnostics.get(document.uri)?.length || 0, 0);

  api.panel.dispose();
  await vscode.commands.executeCommand('ktory.openPreview', document.uri);
  await waitFor(e => e?.snapshot?.payload?.content === '修复完成。', 'close and reopen');
  if (process.env.KTORY_VISUAL_CHECK === '1') {
    await edit(source);
    await vscode.commands.executeCommand('ktory.reloadPreview');
    await waitFor(e => e?.snapshot?.payload?.content === '开场。', 'visual preview');
    await vscode.commands.executeCommand('workbench.action.focusSecondEditorGroup');
    console.log('Visual check: the tested VSIX is open for 45 seconds.');
    await sleep(45000);
  }
  api.panel.dispose();
  await checkLiveDialogueDiagnostics(api);
  await checkProjectDeclarations(api);
  await checkStoryProject(api, waitFor);
  console.log('PASS: VS Code webview boots bundled Rust WASM, reads dirty buffers, preserves Main input and retained auxiliary output, refreshes languages without effects, resets clocks without replacing identity, preserves raw text, rejects stale input, recovers from errors, and reopens cleanly.');
};

async function checkLiveDialogueDiagnostics(api) {
  const doc = await vscode.workspace.openTextDocument({
    language: 'ktory',
    content: '@defaultLang: zh\n-> Scene\n=== Scene ===\n  :\n    @zh: 😀对白\n    @en: Dialogue\n  -> end\n'
  });
  await vscode.window.showTextDocument(doc);
  const codes = () => (api.diagnostics.get(doc.uri) || []).map(item => item.code);
  const waitForCodes = async expected => {
    const deadline = Date.now() + 10000;
    while (Date.now() < deadline) {
      if (JSON.stringify(codes()) === JSON.stringify(expected)) return;
      await sleep(50);
    }
    assert.deepEqual(codes(), expected);
  };
  const replaceLine = async (index, text) => {
    const edit = new vscode.WorkspaceEdit();
    edit.replace(doc.uri, doc.lineAt(index).range, text);
    assert.ok(await vscode.workspace.applyEdit(edit));
  };

  await api.linter.runLint(doc);
  assert.deepEqual(codes(), []);
  await replaceLine(4, '    @zh:');
  await waitForCodes(['KTR_W003']);
  assert.equal(api.diagnostics.get(doc.uri)[0].range.start.line, 3);
  await replaceLine(4, '    @zh: 新对白😀');
  await replaceLine(1, '-> Missing');
  await waitForCodes(['KTR_E004']);
  await replaceLine(1, '-> Scene');
  await waitForCodes([]);
  await replaceLine(1, '-> Missing');
  await waitForCodes(['KTR_E004']);
  await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');
  await waitForCodes([]);
  assert.ok(doc.isClosed, 'closed document releases its live diagnostics');
}

async function checkStoryProject(api, waitFor) {
  const root = vscode.workspace.workspaceFolders[0].uri;
  const header = vscode.Uri.joinPath(root, '_project.ktr');
  const chapter = vscode.Uri.joinPath(root, 'chapter.ktr');
  const script = vscode.Uri.joinPath(root, 'main.ktr');
  const target = './chapter.ktr#market';
  await vscode.workspace.fs.writeFile(header, Buffer.from('@defaultLang: en\n@speaker actor: en="Shared"'));
  await vscode.workspace.fs.writeFile(chapter, Buffer.from('=== market ===\n  actor: Market.'));
  await vscode.workspace.fs.writeFile(script, Buffer.from('-> ' + target));
  const document = await vscode.workspace.openTextDocument(script);
  await vscode.window.showTextDocument(document);
  const at = new vscode.Position(0, 3 + target.length);
  let definitions = [];
  for (let i = 0; i < 50 && definitions.length === 0; i++) {
    definitions = await vscode.commands.executeCommand('vscode.executeDefinitionProvider', script, at) || [];
    if (!definitions.length) await sleep(50);
  }
  assert.equal(definitions[0]?.uri.toString(), chapter.toString());
  const completions = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider', script, at);
  assert.ok(completions.items.some(item => item.label === target));
  assert.ok(!api.diagnostics.get(script)?.some(issue => issue.severity === vscode.DiagnosticSeverity.Error));
  await vscode.commands.executeCommand('ktory.openPreview', script);
  const opened = await waitFor(event => event?.snapshot?.payload?.content === 'Market.', 'cross-file project preview');
  assert.equal(opened.snapshot.payload.filePath, 'chapter.ktr');
  assert.equal(opened.snapshot.payload.speaker, 'Shared');
  console.log('PASS: VS Code resolves project sections, offers completion, and previews shared project dialogue.');
}

async function checkProjectDeclarations(api) {
  const folder = vscode.workspace.workspaceFolders[0].uri;
  const file = (...parts) => vscode.Uri.joinPath(folder, ...parts);
  const write = (uri, text) => vscode.workspace.fs.writeFile(uri, Buffer.from(text));
  const codes = uri => vscode.languages.getDiagnostics(uri).filter(item => item.source === 'Ktory').map(item => item.code);
  const waitForCode = async (uri, code, present = true) => {
    const deadline = Date.now() + 10000;
    while (Date.now() < deadline) {
      if (codes(uri).includes(code) === present) return;
      await sleep(50);
    }
    assert.equal(codes(uri).includes(code), present, `${uri.path}: expected ${code} present=${present}, got ${codes(uri)}`);
  };
  await vscode.workspace.fs.createDirectory(file('Library'));
  await write(file('Library', 'ktory.tags.json'), '{"tags":{}}');
  await vscode.workspace.fs.createDirectory(file('Story'));
  const script = file('Story', 'story.ktr');
  await write(script, '#.sfx(volume=1).glow');
  const doc = await vscode.workspace.openTextDocument(script);
  await vscode.window.showTextDocument(doc);
  await api.linter.runLint(doc);
  assert.deepEqual(codes(script), [], 'generated directory alone leaves tag checks disabled');

  const animation = await vscode.workspace.openTextDocument({
    language: 'ktory', content: [
      '#.showUi(animation=slide(from=left))',
      '#.hideUi(animation=fade(to=bottom))',
      '#.showUi(0.5, animation=fade)',
      '#.portraitEnter(hana, animation=123)',
      '#.portraitExit(hana, animation=instant)',
    ].join('\n')
  });
  await vscode.window.showTextDocument(animation);
  await api.linter.runLint(animation);
  assert.deepEqual(codes(animation.uri), Array(3).fill('stage.invalid-argument'));
  assert.deepEqual(vscode.languages.getDiagnostics(animation.uri)
    .filter(item => item.code === 'stage.invalid-argument').map(item => item.range.start.line), [1, 2, 3]);
  const direction = animation.lineAt(0).text.indexOf('left');
  const options = await vscode.commands.executeCommand('vscode.executeCompletionItemProvider',
    animation.uri, new vscode.Position(0, direction));
  assert.ok(options.items.some(item => item.label === 'bottom'));
  await vscode.commands.executeCommand('workbench.action.revertAndCloseActiveEditor');

  const first = file('ktory.tags.json');
  await write(first, '{"tags":{"glow":{}}}');
  await waitForCode(script, 'KTR_W007');
  assert.deepEqual(codes(script), ['KTR_W007']);

  const second = file('Story', 'ktory.tags.json');
  await write(second, '{"tags":{"sfx":{}}}');
  await waitForCode(script, 'KTR_W008');
  await waitForCode(second, 'KTR_D003');
  assert.deepEqual(codes(script), ['KTR_W008']);
  await write(first, '{"tags":{"sfx":{"openArgs":true},"glow":{}}}');
  await waitForCode(first, 'KTR_D004');
  await waitForCode(script, 'KTR_W008', false);
  assert.deepEqual(codes(script), []);

  await write(second, '{\n  "tags": { "wait": {} }\n}');
  await waitForCode(second, 'KTR_D002');
  const error = vscode.languages.getDiagnostics(second).find(item => item.code === 'KTR_D002');
  assert.equal(error.range.start.line, 1);
  await vscode.workspace.fs.delete(first);
  await waitForCode(first, 'KTR_D004', false);
  await waitForCode(second, 'KTR_D003', false);
  await write(second, '{"tags":{}}');
  await waitForCode(script, 'KTR_W007');

  const edit = new vscode.WorkspaceEdit();
  edit.insert(script, new vscode.Position(0, 0), '@tagCheck: off\n');
  assert.ok(await vscode.workspace.applyEdit(edit));
  await waitForCode(script, 'KTR_W007', false);
  await vscode.workspace.fs.delete(second);
  console.log('PASS: VS Code discovers project declarations, publishes file diagnostics, and rechecks open scripts on changes.');
}
