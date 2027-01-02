const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const tm = require('vscode-textmate');
const onig = require('vscode-oniguruma');
const root = path.resolve(__dirname, '..');
const { extensionRoot, readerRoot, buildRoot } = require('../scripts/paths.cjs');

test('the contributed TextMate grammar highlights a representative .ktr document', async () => {
  const wasm = fs.readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm'));
  await onig.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength));
  const registry = new tm.Registry({
    onigLib: Promise.resolve({ createOnigScanner: patterns => new onig.OnigScanner(patterns), createOnigString: value => new onig.OnigString(value) }),
    loadGrammar: async scope => scope === 'source.ktory' ? JSON.parse(fs.readFileSync(path.join(root, 'syntaxes/ktory.tmLanguage.json'), 'utf8')) : null
  });
  const grammar = await registry.loadGrammar('source.ktory');
  for (const [line, expected] of [
    ['@defaultLang: zh', 'variable.language.metadata.ktory'],
    ['  @PrimaryLang = en', 'variable.language.metadata.ktory'],
    ['  @PrimaryLang = en', 'constant.other.locale.ktory'],
    ['\t@secondaryLang: fr-CA', 'constant.other.locale.ktory'],
    ['  @SECONDARYLANG = OFF', 'variable.language.metadata.ktory'],
    ['  @SECONDARYLANG = OFF', 'constant.language.ktory'],
    ['@tagCheck: OFF', 'variable.language.metadata.ktory'],
    ['@tagCheck: OFF', 'constant.language.ktory'],
    ['// author note', 'comment.line.double-slash.ktory'],
    ['=== Start ===', 'keyword.control.section.ktory'],
    ['  #choice.loop', 'keyword.control.anchor.ktory'],
    ['#if has_key', 'keyword.control.conditional.ktory'],
    ['  #elif has_pass', 'keyword.control.conditional.ktory'],
    ['  #else // fallback', 'keyword.control.conditional.ktory'],
    ['  # ELSE .wait(1)', 'keyword.control.conditional.ktory'],
    ['#parallel', 'invalid.deprecated.parallel.ktory'],
    ['  #lane dialogue', 'invalid.deprecated.lane.ktory'],
    ['    #LANE lyrics_2-id // background', 'invalid.deprecated.lane-name.ktory'],
    ['#.sfx("wind.ogg").wait(seconds=1).next()', 'keyword.control.anchor.ktory'],
    ['#.clock(name="bgm", source="music.position")', 'entity.name.function.decorator.ktory'],
    ['#.resetClock(name="bgm")', 'entity.name.function.decorator.ktory'],
    ['#.track(source="Lyrics", name="lyric")', 'entity.name.function.decorator.ktory'],
    ['#.awaitTrack(name="lyric")', 'entity.name.function.decorator.ktory'],
    [': 歌词 .at(value=3, clock="bgm").duration(seconds=2)', 'entity.name.function.decorator.ktory'],
    ['  * [继续] => Next', 'string.quoted.choice.ktory'],
    ['    .sfx("bell")', 'entity.name.function.decorator.ktory'],
    ['    @en: Hello.', 'constant.other.locale.ktory'],
    ['@speaker alice: zh="爱丽丝" | en="Alice"', 'keyword.declaration.speaker.ktory'],
    ['  @speaker alice_2-id ： zh="爱丽丝"', 'entity.name.type.speaker.ktory'],
    ['@speaker: zh="爱丽丝"', 'keyword.declaration.speaker.ktory'],
    ['Alice: Hello.', 'entity.name.type.speaker.ktory'],
    ['-> end', 'keyword.control.flow.ktory']
  ]) {
    assert.ok(grammar.tokenizeLine(line, tm.INITIAL).tokens.some(token => token.scopes.includes(expected)), `${line}: ${expected}`);
  }
  const declaration = '@speaker alice: zh="爱丽丝"';
  const tokens = grammar.tokenizeLine(declaration, tm.INITIAL).tokens;
  const scopeAt = index => tokens.find(token => token.startIndex <= index && token.endIndex > index).scopes;
  assert.ok(scopeAt(declaration.indexOf('alice')).includes('entity.name.type.speaker.ktory'));
  assert.ok(!scopeAt(declaration.indexOf('zh=')).includes('entity.name.type.speaker.ktory'), 'declaration header ends at the colon');
  for (const line of ['  @en: Hello.', '@speakerName: Hello.']) {
    const scopes = grammar.tokenizeLine(line, tm.INITIAL).tokens.flatMap(token => token.scopes);
    assert.ok(scopes.includes('constant.other.locale.ktory'));
    assert.ok(!scopes.includes('keyword.declaration.speaker.ktory'));
    assert.ok(!scopes.includes('entity.name.type.speaker.ktory'));
  }
  for (const line of ['  * [@zh: "继续"]', '    [@en: "Continue"]', '    [@ja: 続ける]']) {
    const scopes = grammar.tokenizeLine(line, tm.INITIAL).tokens.flatMap(token => token.scopes);
    assert.ok(scopes.includes('string.quoted.choice.ktory'), `${line} must be scoped as choice`);
    assert.ok(scopes.includes('constant.other.locale.ktory'), `${line} must recognize locale tag`);
    assert.ok(!scopes.includes('entity.name.type.speaker.ktory'), `${line} must not be misidentified as speaker`);
  }
  assert.ok(scopeAt(declaration.indexOf('zh=')).includes('constant.other.locale.ktory'));
  const off = grammar.tokenizeLine('  @secondaryLang: off', tm.INITIAL).tokens;
  assert.ok(!off.some(token => token.scopes.includes('constant.other.locale.ktory')));
  const anonymous = '#.sfx("wind.ogg").wait(seconds=1).next()';
  const anonymousTokens = grammar.tokenizeLine(anonymous, tm.INITIAL).tokens;
  const anonymousScope = index => anonymousTokens.find(t => t.startIndex <= index && t.endIndex > index).scopes;
  assert.ok(anonymousScope(0).includes('keyword.control.anchor.ktory'));
  assert.ok(anonymousScope(anonymous.indexOf('.sfx')).includes('entity.name.function.decorator.ktory'));
  assert.ok(anonymousScope(anonymous.indexOf('.ogg')).includes('string.quoted.double.ktory'));
  assert.ok(!anonymousScope(anonymous.indexOf('.ogg')).includes('entity.name.function.decorator.ktory'));
  const awaitedTrack = '#.track(source="Init", name="init").await';
  const awaitedTokens = grammar.tokenizeLine(awaitedTrack, tm.INITIAL).tokens;
  assert.ok(awaitedTokens.find(token => token.startIndex <= awaitedTrack.indexOf('.await') && token.endIndex > awaitedTrack.indexOf('.await'))
    .scopes.includes('entity.name.function.decorator.ktory'));
  const lane = '  #lane lyrics_2-id // background';
  const laneTokens = grammar.tokenizeLine(lane, tm.INITIAL).tokens;
  const laneScope = index => laneTokens.find(t => t.startIndex <= index && t.endIndex > index).scopes;
  assert.ok(laneScope(lane.indexOf('#lane')).includes('invalid.deprecated.lane.ktory'));
  assert.ok(laneScope(lane.indexOf('lyrics_2-id')).includes('invalid.deprecated.lane-name.ktory'));
  assert.ok(laneScope(lane.indexOf('//')).includes('comment.line.double-slash.ktory'));
  for (const line of ['#parallelized', '#lanes dialogue', ': #lane prose', '// #parallel', '"#lane quoted"']) {
    const scopes = grammar.tokenizeLine(line, tm.INITIAL).tokens.flatMap(t => t.scopes);
    assert.ok(!scopes.includes('invalid.deprecated.parallel.ktory'), `${line} must not be a parallel header`);
    assert.ok(!scopes.includes('invalid.deprecated.lane.ktory'), `${line} must not be a lane header`);
  }
  for (const line of ['#elseif', '#iffy', ': #if prose', '// #elif', '"#else quoted"', '? {guard} plain']) {
    const scopes = grammar.tokenizeLine(line, tm.INITIAL).tokens.flatMap(t => t.scopes);
    assert.ok(!scopes.includes('keyword.control.conditional.ktory'), line);
  }
  const invalidColon = 'invalid.illegal.conditional-colon.ktory';
  for (const line of ['#if x:', '  #elif x: // comment', '#else: .wait(1)']) {
    const tokens = grammar.tokenizeLine(line, tm.INITIAL).tokens;
    const colon = tokens.find(token => token.startIndex <= line.indexOf(':') && token.endIndex > line.indexOf(':'));
    assert.ok(colon.scopes.includes(invalidColon), line);
  }
  for (const line of ['#if x:y', '#if "x:"', '#if x // comment:']) {
    assert.ok(!grammar.tokenizeLine(line, tm.INITIAL).tokens.some(token => token.scopes.includes(invalidColon)), line);
  }
  registry.dispose();
});

test('decorator highlighting distinguishes prose dots from trailing and directive tags', async () => {
  const wasm = fs.readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm'));
  await onig.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength));
  const registry = new tm.Registry({
    onigLib: Promise.resolve({ createOnigScanner: patterns => new onig.OnigScanner(patterns), createOnigString: value => new onig.OnigString(value) }),
    loadGrammar: async () => JSON.parse(fs.readFileSync(path.join(root, 'syntaxes/ktory.tmLanguage.json'), 'utf8'))
  });
  const grammar = await registry.loadGrammar('source.ktory');
  const decorators = line => grammar.tokenizeLine(line, tm.INITIAL).tokens
    .filter(token => token.scopes.includes('entity.name.function.decorator.ktory'))
    .map(token => line.slice(token.startIndex, token.endIndex));
  try {
    for (const line of [
      '....wait', ': ....wait', 'Alice: ....wait', '@en: ....wait',
      ': wait...please', ': example.com', ': story.ktr', ': version 1.2',
      ': 请打开 .ktr 文件。', ': .wait is ordinary prose here.',
      ': "a .wait"', ': \\.wait', '* [....wait]', '// .wait',
      ': \\<.wait(0.3)> <color=green>raw</color>', ': \\</.b> < .b>',
      ': [基准]{注音} **bold** _italics_ ~~struck~~',
      '#if inventory.has_key // <.wait(2)>'
    ]) assert.deepEqual(decorators(line), [], line);
    for (const [line, expected] of [
      ['  .wait', ['.wait']],
      ['  .wait(0).next .custom_tag', ['.wait', '.next', '.custom_tag']],
      ['#choice.loop', ['.loop']],
      ['#.sfx("wind.ogg").wait(seconds=1).next()', ['.sfx', '.wait', '.next']],
      [': ....wait .next', ['.next']],
      ['Alice: Hello. .wait(seconds=1).next // .ignored', ['.wait', '.next']],
      ['@en: Hello .sfx("a) .wav").next', ['.sfx', '.next']],
      [": Hello .sfx('it\\'s.wav').next", ['.sfx', '.next']],
      ['* [Continue] .once', ['.once']],
      [': <.wait(0.3)><.b>Text</.b> .next', ['<.wait', '(0.3)', '>', '<.b', '>', '</.b>', '.next']],
      [': \\\\<.wait(0.3)>', ['<.wait', '(0.3)', '>']],
      ['  * [@en: <.em>Continue</.i>] -> Next', ['<.em', '>', '</.i>']],
      ['  [@ja: "<.s>戻る</.s>"]', ['<.s', '>', '</.s>']],
      ['  @en: "<.strong>Reader</.strong>"', ['<.strong', '>', '</.strong>']],
      ['#elif inventory.has_key .custom(1.5)', ['.custom']],
      ['#else.wait(1)', ['.wait']]
    ]) assert.deepEqual(decorators(line), expected, line);
    for (const line of [
      '#.cue(point(1, 2), animation=fade(from=0.5, to=1)).wait(1)',
      ': Read .cue(point(1, 2), animation=fade(from="x,)", to=1)).wait(1)',
      '* [Next] .cue(point(1, 2), animation=fade(from=0, to=1)).wait(1)',
    ]) {
      const parts = grammar.tokenizeLine(line, tm.INITIAL).tokens;
      const values = parts.filter(t => t.scopes.includes('entity.name.function.decorator.value.ktory'));
      assert.deepEqual(values.map(t => line.slice(t.startIndex, t.endIndex)), ['point', 'fade'], line);
      assert.deepEqual(decorators(line), ['.cue', '.wait'], line);
      const keys = parts.filter(t => t.scopes.includes('variable.parameter.ktory'));
      assert.deepEqual(keys.map(t => line.slice(t.startIndex, t.endIndex)), ['animation', 'from', 'to'], line);
    }
    for (const line of [': point(1, 2)', '#.cue("point(1, 2)")', ': .cue(point(1, 2)) is text']) {
      const parts = grammar.tokenizeLine(line, tm.INITIAL).tokens;
      assert.ok(!parts.some(t => t.scopes.includes('entity.name.function.decorator.value.ktory')), line);
    }
    const speakerLine = '<.ruby("A:B")>Alice</.ruby>: hello';
    const tokens = grammar.tokenizeLine(speakerLine, tm.INITIAL).tokens;
    const at = text => tokens.find(t => t.startIndex <= speakerLine.indexOf(text) && t.endIndex > speakerLine.indexOf(text)).scopes;
    assert.ok(at('<.ruby').includes('entity.name.function.decorator.ktory'));
    assert.ok(at('A:B').includes('string.quoted.double.ktory'));
    assert.ok(at('Alice').includes('entity.name.type.speaker.ktory'));
    assert.ok(at('</.ruby>').includes('entity.name.function.decorator.ktory'));
    assert.ok(!at('hello').includes('entity.name.type.speaker.ktory'));

    const escapes = [String.raw`\*`, String.raw`\_`, String.raw`\~`, String.raw`\[`, String.raw`\]`,
      String.raw`\{`, String.raw`\}`, String.raw`\\`, String.raw`\<`];
    for (const line of [`: ${escapes.join(' ')} \\q \\.`, `@speaker a: en="${escapes.join(' ')} \\q"`]) {
      const tokens = grammar.tokenizeLine(line, tm.INITIAL).tokens;
      assert.deepEqual(tokens.filter(token => token.scopes.includes('constant.character.escape.ktory'))
        .map(token => line.slice(token.startIndex, token.endIndex)), escapes, line);
    }

    for (const line of [': [基准]{注音} **粗体** _斜体_ ~~删除线~~', '**粗体**', '* standalone symbol']) {
      assert.deepEqual(grammar.tokenizeLine(line, tm.INITIAL).tokens.flatMap(t => t.scopes), ['source.ktory'], line);
    }
  } finally { registry.dispose(); }
});

test('language configuration no longer pairs obsolete guard braces', () => {
  const config = JSON.parse(fs.readFileSync(path.join(root, 'language-configuration.json'), 'utf8'));
  assert.ok(!config.autoClosingPairs.some(({ open }) => open === '{'));
  assert.ok(!config.surroundingPairs.some(([open]) => open === '{'));
  assert.ok(!config.brackets.some(([open]) => open === '{'));
});

test('raw fences protect inline and multilingual multiline content with exact delimiter lengths', async () => {
  const wasm = fs.readFileSync(require.resolve('vscode-oniguruma/release/onig.wasm'));
  await onig.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength));
  const registry = new tm.Registry({
    onigLib: Promise.resolve({ createOnigScanner: patterns => new onig.OnigScanner(patterns), createOnigString: value => new onig.OnigString(value) }),
    loadGrammar: async () => JSON.parse(fs.readFileSync(path.join(root, 'syntaxes/ktory.tmLanguage.json'), 'utf8'))
  });
  const grammar = await registry.loadGrammar('source.ktory');
  const rawScope = 'string.quoted.raw.ktory';
  const scopesAt = (tokens, index) => tokens.find(t => t.startIndex <= index && t.endIndex > index).scopes;
  try {
    for (const line of [
      "Alice: 我想写'''.wait''' .next", ': "请写\'\'\'.wait\'\'\'。" .next',
      "  @en: before'''// .wait [x]{y}''' .next", "  + [@en: '''[literal] .wait'''] .next"
    ]) {
      const tokens = grammar.tokenizeLine(line, tm.INITIAL).tokens;
      const scopes = scopesAt(tokens, line.indexOf('.wait'));
      assert.ok(scopes.includes(rawScope), line);
      assert.ok(!scopes.includes('entity.name.function.decorator.ktory'), line);
      assert.ok(!scopes.includes('comment.line.double-slash.ktory'), line);
      assert.ok(scopesAt(tokens, line.indexOf('.next')).includes('entity.name.function.decorator.ktory'), line);
    }
    let stack = tm.INITIAL;
    for (const [line, raw] of [
      ['Alice:', false], ["  @zh: ''''", true], ['    // .wait', true],
      ["    ''' shorter fence", true], ['#lane literal', true], ['@en: also literal', true],
      ["  ''''", true], ['  @en: translation .next', false]
    ]) {
      const result = grammar.tokenizeLine(line, stack);
      stack = result.ruleStack;
      assert.equal(result.tokens.some(t => t.scopes.includes(rawScope)), raw, line);
      if (raw) assert.ok(!result.tokens.filter(t => t.scopes.includes(rawScope)).some(t => t.scopes.some(scope => /^(comment|constant.other.locale|keyword.control|entity.name.function)/.test(scope))), line);
    }
    const code = grammar.tokenizeLine('#.sfx("\'\'\'")', tm.INITIAL);
    assert.ok(!code.tokens.some(t => t.scopes.includes(rawScope)), 'decorator strings retain their own quoting rules');
    const { createKtoryHighlighter } = await import('../../Ktory.Highlighting/renderer.mjs');
    const highlighter = await createKtoryHighlighter(tm, onig, JSON.parse(fs.readFileSync(path.join(root, 'syntaxes/ktory.tmLanguage.json'), 'utf8')));
    try {
      const html = highlighter.highlightLines(": '''\n// <.b><.wait(1)></.b>\n'''")[1];
      assert.ok(html.includes('ktr-string'));
      assert.ok(!html.includes('ktr-comment') && !html.includes('ktr-decorator'));
      assert.ok(html.includes('&lt;.b&gt;&lt;.wait(1)&gt;&lt;/.b&gt;'));
      assert.deepEqual(highlighter.sourceLocales("@defaultLang: zh\nAlice:\n  @en: '''\n@fr: literal\n'''\n// @de: comment"), ['zh', 'en']);
      assert.deepEqual(highlighter.sourceLocales([
        '@defaultLang: ja', '=== Song ===', '  @defaultLang = en', '  @PrimaryLang: it',
        '  @SecondaryLang = OFF', '  : Song', '    @zh: 歌词', '=== Outro ===', '  @secondaryLang: fr-CA'
      ].join('\n')), ['ja', 'en', 'it', 'zh', 'fr-CA']);
    } finally { highlighter.dispose(); }
  } finally { registry.dispose(); }
});

test('the portal consumes the extension grammar instead of maintaining another copy', () => {
  const config = fs.readFileSync(path.resolve(root, '../../website/astro.config.mjs'), 'utf8');
  assert.ok(config.includes('../src/Ktory.VSCode/syntaxes/ktory.tmLanguage.json'));
  assert.equal(fs.existsSync(path.resolve(root, '../../website/src/grammars/ktory.tmLanguage.json')), false);
  const homepage = fs.readFileSync(path.resolve(root, '../../website/src/lib/highlighter.ts'), 'utf8');
  assert.ok(homepage.includes('../../../src/Ktory.VSCode/syntaxes/ktory.tmLanguage.json'));
  assert.ok(homepage.includes('Ktory.Highlighting/renderer.mjs'));
  const readerGrammar = fs.readFileSync(path.join(readerRoot, 'highlighting/ktory.tmLanguage.json'), 'utf8');
  assert.equal(readerGrammar, fs.readFileSync(path.join(root, 'syntaxes/ktory.tmLanguage.json'), 'utf8'));
});

test('the offline bundle contains the Rust WASM core and shared Reader assets', () => {
  const wasm = fs.readFileSync(path.join(readerRoot, 'ktory_wasm.wasm'));
  assert.ok(WebAssembly.validate(wasm));
  assert.equal(JSON.parse(fs.readFileSync(path.join(readerRoot, 'package.json'), 'utf8')).type, 'module');
  for (const file of ['ktory-wasm.js', 'ktory-wasm.d.ts']) {
    assert.equal(fs.readFileSync(path.join(readerRoot, file), 'utf8'),
      fs.readFileSync(path.resolve(root, '../../packages/ktory-wasm', file), 'utf8'));
  }
  for (const file of ['textmate-LICENSE.md', 'oniguruma-LICENSE.txt', 'oniguruma-NOTICES.txt']) {
    assert.ok(fs.existsSync(path.join(readerRoot, 'highlighting', file)));
  }
  assert.equal(fs.readFileSync(path.join(readerRoot, 'app.js'), 'utf8'),
    fs.readFileSync(path.resolve(root, '../Ktory.Reader/wwwroot/app.js'), 'utf8'));
  assert.match(JSON.parse(fs.readFileSync(path.join(readerRoot, 'build-info.json'), 'utf8')).sourceCommit, /^[a-f0-9]{40}$/);
});

test('the offline extension reader excludes the sample catalog, scripts, portraits and audio', () => {
  assert.ok(!fs.existsSync(path.join(readerRoot, 'samples.json')));
  function scan(dir) {
    for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
      const full = path.join(dir, entry.name);
      if (entry.isDirectory()) {
        assert.ok(!['portraits', 'audio'].includes(entry.name), `media directory should not be bundled: ${full}`);
        scan(full);
      } else {
        assert.ok(!/\.(ktr|ktory)$/i.test(entry.name), `sample script should not be bundled: ${entry.name}`);
        assert.ok(!/\.(mp3|m4a|ogg|wav)$/i.test(entry.name), `audio file should not be bundled: ${entry.name}`);
      }
    }
  }
  scan(readerRoot);

  const readerMarkup = fs.readFileSync(path.join(readerRoot, 'index.html'), 'utf8');
  assert.doesNotMatch(readerMarkup, /portrait-stage|portraitSlot/);
  assert.match(readerMarkup, /http-equiv="Content-Security-Policy"/);
  const extensionSource = fs.readFileSync(path.join(root, 'extension.js'), 'utf8');
  assert.match(extensionSource, /http-equiv="Content-Security-Policy"/);
  assert.match(extensionSource, /data-standalone/);
  assert.match(fs.readFileSync(path.join(readerRoot, 'app.js'), 'utf8'),
    /if \(!window\.ktoryReaderHost\) \{\s+try \{\s+const \{createReaderStage\}/);
});

test('the staged extension includes current runtime sources and no build tooling', () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(extensionRoot, 'package.json'), 'utf8'));
  assert.equal(manifest.scripts, undefined);
  assert.equal(manifest.devDependencies, undefined);
  for (const file of [
    'extension.js', 'webview.js', 'linter.js', 'webview.css', 'LICENSE.txt', 'syntaxes/ktory.tmLanguage.json',
    'README.md', 'README.zh-CN.md', 'README.ja.md', 'CHANGELOG.md',
    'package.nls.json', 'package.nls.zh-cn.json', 'package.nls.ja.json',
    'l10n/bundle.l10n.json', 'l10n/bundle.l10n.zh-cn.json', 'l10n/bundle.l10n.ja.json'
  ]) {
    assert.equal(fs.readFileSync(path.join(extensionRoot, file), 'utf8'), fs.readFileSync(path.join(root, file), 'utf8'));
  }
  for (const directory of ['node_modules', 'scripts', 'test']) {
    assert.equal(fs.existsSync(path.join(extensionRoot, directory)), false);
  }
  assert.equal(fs.existsSync(buildRoot), false, 'temporary publish output is cleaned after building');
  assert.equal(fs.existsSync(path.join(root, 'reader')), false, 'generated Reader stays outside the source tree');
});

test('the extension contributes localization files and bundles for zh-cn, en, and ja', () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
  assert.equal(manifest.l10n, './l10n');
  assert.ok(manifest.contributes.configuration);
  assert.ok(manifest.contributes.configuration.properties['ktory.preview.uiLanguage']);

  const nlsEn = JSON.parse(fs.readFileSync(path.join(root, 'package.nls.json'), 'utf8'));
  const nlsZh = JSON.parse(fs.readFileSync(path.join(root, 'package.nls.zh-cn.json'), 'utf8'));
  const nlsJa = JSON.parse(fs.readFileSync(path.join(root, 'package.nls.ja.json'), 'utf8'));
  for (const key of Object.keys(nlsEn)) {
    assert.ok(nlsZh[key], `missing zh-cn nls key: ${key}`);
    assert.ok(nlsJa[key], `missing ja nls key: ${key}`);
  }

  const l10nEn = JSON.parse(fs.readFileSync(path.join(root, 'l10n/bundle.l10n.json'), 'utf8'));
  const l10nZh = JSON.parse(fs.readFileSync(path.join(root, 'l10n/bundle.l10n.zh-cn.json'), 'utf8'));
  const l10nJa = JSON.parse(fs.readFileSync(path.join(root, 'l10n/bundle.l10n.ja.json'), 'utf8'));
  for (const key of Object.keys(l10nEn)) {
    assert.ok(l10nZh[key], `missing zh-cn l10n key: ${key}`);
    assert.ok(l10nJa[key], `missing ja l10n key: ${key}`);
  }
});

test('the package manifest declares an icon file that exists on disk', () => {
  const manifest = JSON.parse(fs.readFileSync(path.join(root, 'package.json'), 'utf8'));
  assert.ok(manifest.icon, 'package.json must declare an icon');
  assert.ok(fs.existsSync(path.join(root, manifest.icon)), 'the icon file must exist');
});

test('shared HTML renderer preserves anonymous anchors, quoted filenames and escaped source', async () => {
  const { createKtoryHighlighter } = await import('../../Ktory.Highlighting/renderer.mjs');
  const grammar = JSON.parse(fs.readFileSync(path.join(root, 'syntaxes/ktory.tmLanguage.json'), 'utf8'));
  const highlighter = await createKtoryHighlighter(tm, onig, grammar);
  try {
    const [line, escaped] = highlighter.highlightLines('#.sfx("wind.ogg").wait(seconds=1).next()\n: <img src=x onerror=alert(1)>');
    assert.match(line, /^<span class="ktr-token ktr-keyword"[^>]*>#<\/span>/);
    assert.match(line, /<span class="ktr-token ktr-string"[^>]*>&quot;wind\.ogg&quot;<\/span>/);
    assert.ok(!escaped.includes('<img'));
    assert.ok(escaped.includes('&lt;img'));
    const [parallel, lane] = highlighter.highlightLines('#parallel\n  #lane lyrics');
    assert.match(parallel, /class="ktr-token ktr-invalid"[^>]*>#parallel<\/span>/);
    assert.match(lane, /class="ktr-token ktr-invalid"[^>]*>#lane<\/span>/);
    assert.match(lane, /class="ktr-token ktr-invalid"[^>]*>lyrics<\/span>/);
    const [condition, label, speaker] = highlighter.highlightLines(
      '#if has_key\n  * [@en: "<.b>Open</.b>"]\n@speaker al: en="<.i>Alice</.i>"');
    assert.match(condition, /class="ktr-token ktr-keyword"[^>]*>#if<\/span>/);
    assert.match(label, /class="ktr-token ktr-decorator"[^>]*>&lt;\/\.b&gt;<\/span>/);
    assert.match(label, /class="ktr-token ktr-locale"[^>]*>@en<\/span>/);
    assert.match(speaker, /class="ktr-token ktr-decorator"[^>]*>&lt;\/\.i&gt;<\/span>/);
  } finally { highlighter.dispose(); }
});

test('linter service parses .ktr scripts and produces diagnostics via bundled WASM', async () => {
  const { lintScript } = require('../linter.js');

  const valid = await lintScript('@defaultLang: zh\n: 开场\n', readerRoot);
  assert.equal(valid.length, 0);

  const error = await lintScript('=== Start ===\n  -> Missing\n', readerRoot);
  assert.equal(error.length, 1);
  assert.equal(error[0].severity, 1);
  assert.equal(error[0].code, 'KTR_E004');

  const warn = await lintScript('@speaker alice: zh="爱丽丝"\nalice: 对白\n=== Aside ===\n  : 独立\n  -> return\n', readerRoot);
  assert.ok(warn.some(item => item.code === 'KTR_W002'));
  assert.ok(warn.some(item => item.severity === 2));

  const parallel = await lintScript('#parallel\n  #lane dialogue\n    : line\n  #lane lyrics\n    #AUTO.wait(seconds=1)\n    : lyric\n', readerRoot);
  assert.ok(parallel.some(item => item.severity === 1 && item.code === 'KTR_E011'));
  const duplicateLane = await lintScript('#parallel\n  #lane first\n    : one\n  #lane FIRST\n    : two\n', readerRoot);
  assert.equal(duplicateLane.length, 1);
  assert.equal(duplicateLane[0].code, 'KTR_E011');
  assert.equal(duplicateLane[0].line, 1);
  const clocks = await lintScript('#.playBgm("song.ogg").clock(name="bgm", source="music.position").next\n: lyric .at(5, clock="bgm").wait(2).next(1)\n#.resetClock("bgm")\n', readerRoot);
  assert.equal(clocks.length, 0);
  const invalidClock = await lintScript(': prelude\n#.clock(name="bgm", source=12)\n', readerRoot);
  assert.equal(invalidClock.length, 1);
  assert.equal(invalidClock[0].severity, 1);
  assert.equal(invalidClock[0].line, 2);
});

test('rewriting all obsolete syntax resolves overlapping guard and style edits', async () => {
  const { getLintRuntime, rewriteAllLegacySyntax } = require('../linter.js');
  const runtime = await getLintRuntime(readerRoot);
  const original = ['? {first} : 😀 **Open** _now_',
    '? {ready} #choice', '  * [~~Leave~~]', '  .loop',
    '? {last} : [光]{ひかり}'].join('\r\n');
  const diagnostics = runtime.lint(original);
  assert.equal(diagnostics.filter(item => item.code === 'KTR_E015' && item.fix).length, 3);
  const result = rewriteAllLegacySyntax(original, diagnostics, source => runtime.lint(source));
  assert.deepEqual([...result.notices], ['Menu tags will also run when the condition is false.']);
  assert.equal(result.source, ['#if first', '  : 😀 <.b>Open</.b> <.i>now</.i>',
    '#choice', '  #if ready', '    * [<.s>Leave</.s>]', '  .loop',
    '#if last', '  : <.ruby("ひかり")>光</.ruby>'].join('\r\n'));
  assert.deepEqual(runtime.lint(result.source), []);
});

test('bundled WASM lints project tags and reports declaration errors separately', async () => {
  const { getLintRuntime } = require('../linter.js');
  const runtime = await getLintRuntime(readerRoot);
  const script = '#.portriat(hero).next';

  assert.deepEqual(runtime.lint(script), []);
  const valid = runtime.lintWithDeclarations(script, '{"tags":{"portrait":{"openArgs":true}}}');
  assert.deepEqual(valid.declarationErrors, []);
  assert.equal(valid.scriptDiagnostics.length, 1);
  assert.deepEqual(valid.scriptDiagnostics[0], {
    severity: 2, code: 'KTR_W007', message: "Tag '.portriat' is not declared. Did you mean '.portrait'?",
    line: 1, column: 2, endLine: 1, endColumn: 17
  });

  const invalid = runtime.lintWithDeclarations('-> Missing\n' + script, '{\n  "tags": { "wait": {} }\n}');
  assert.deepEqual(invalid.scriptDiagnostics.map(d => d.code), ['KTR_E004']);
  assert.equal(invalid.declarationErrors.length, 1);
  assert.equal(invalid.declarationErrors[0].severity, 1);
  assert.equal(invalid.declarationErrors[0].line, 2);
  assert.equal(invalid.declarationErrors[0].column, 13);
  assert.match(invalid.declarationErrors[0].message, /'wait' is a reserved Ktory tag/);
});

test('workspace declaration discovery excludes generated folders and other workspace roots', async () => {
  const { findDeclarationFiles } = require('../linter.js');
  const uri = path => ({ path, toString: () => path });
  const folder = { uri: uri('/workspace') };
  const nested = { uri: uri('/workspace/other') };
  const candidates = [
    uri('/workspace/ktory.tags.json'), uri('/workspace/Content/ktory.tags.json'),
    uri('/workspace/Library/ktory.tags.json'), uri('/workspace/Content/Obj/ktory.tags.json'),
    uri('/workspace/other/ktory.tags.json'), uri('/workspace/Content/game.tags.json')
  ];
  class RelativePattern {
    constructor(base, pattern) { Object.assign(this, { base, pattern }); }
  }
  const workspace = {
    async findFiles(include, exclude) {
      assert.equal(include.base, folder);
      assert.equal(include.pattern, '**/ktory.tags.json');
      assert.match(exclude, /node_modules,\.git,Library,Temp,Logs,.*Intermediate,Saved,\.godot/);
      return candidates;
    },
    getWorkspaceFolder: target => target.path.startsWith('/workspace/other/') ? nested : folder
  };
  assert.deepEqual(await findDeclarationFiles(folder, workspace, RelativePattern), candidates.slice(0, 2));
});

test('workspace WASM lint merges declarations, preserves file errors and respects the file opt-out', async () => {
  const { lintProject } = require('../linter.js');
  const script = '#.sfx(volume=1).glow.unknown';
  const files = {
    '/game/ktory.tags.json': '{"tags":{"sfx":{},"glow":{}}}',
    '/game/Story/ktory.tags.json': '{"tags":{"sfx":{"openArgs":true}}}',
    '/game/Broken/ktory.tags.json': '{\n  "tags": { "wait": {} }\n}'
  };
  const merged = await lintProject(script, files, readerRoot);
  assert.deepEqual(merged.scriptDiagnostics.map(d => d.code), ['KTR_W007']);
  assert.deepEqual(merged.declarationDiagnostics.map(d => d.diagnostic.code).sort(), ['KTR_D002', 'KTR_D003', 'KTR_D004']);
  const malformed = merged.declarationDiagnostics.find(d => d.diagnostic.code === 'KTR_D002');
  assert.equal(malformed.path, '/game/Broken/ktory.tags.json');
  assert.equal(malformed.diagnostic.line, 2);
  assert.deepEqual((await lintProject(script, {}, readerRoot)).scriptDiagnostics, []);
  const optOut = await lintProject('@tagCheck: off\n' + script, files, readerRoot);
  assert.deepEqual(optOut.scriptDiagnostics, []);
  assert.deepEqual(optOut.declarationDiagnostics, merged.declarationDiagnostics);
});

test('linter initializes without proxy fetch protocol errors when global fetch rejects non-http URLs', async () => {
  const originalFetch = globalThis.fetch;
  globalThis.fetch = async url => {
    if (!String(url).startsWith('http:') && !String(url).startsWith('https:')) {
      throw new Error(`InvalidArgumentError: Invalid URL protocol: the URL must start with http: or https:. Got: ${url}`);
    }
    return originalFetch ? originalFetch(url) : { ok: false };
  };
  try {
    delete require.cache[require.resolve('../linter.js')];
    const { lintScript } = require('../linter.js');
    const result = await lintScript(': 开场\n', readerRoot);
    assert.ok(Array.isArray(result));
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test('linter initialization shares the pending load and retries after a failure', async () => {
  delete require.cache[require.resolve('../linter.js')];
  const { getLintRuntime, lintScript } = require('../linter.js');
  const missingReader = path.join(readerRoot, 'missing');
  const pending = getLintRuntime(missingReader);
  assert.equal(getLintRuntime(missingReader), pending);
  await assert.rejects(pending, { code: 'ENOENT' });
  assert.deepEqual(await lintScript(': Ready', readerRoot), []);
});

function createMockVscode() {
  class Position {
    constructor(line, character) {
      this.line = line;
      this.character = character;
    }
    translate(lineDelta = 0, characterDelta = 0) {
      return new Position(this.line + lineDelta, this.character + characterDelta);
    }
  }
  class Range {
    constructor(startOrLine, endOrChar, endLine, endChar) {
      if (typeof startOrLine === 'number') {
        this.start = new Position(startOrLine, endOrChar);
        this.end = new Position(endLine, endChar);
      } else {
        this.start = startOrLine;
        this.end = endOrChar;
      }
    }
  }
  class Location {
    constructor(uri, rangeOrPosition) {
      this.uri = uri;
      this.range = rangeOrPosition instanceof Position
        ? new Range(rangeOrPosition, rangeOrPosition)
        : rangeOrPosition;
    }
  }
  class MarkdownString {
    constructor(value = '') {
      this.value = value;
    }
  }
  class Hover {
    constructor(contents, range) {
      this.contents = contents;
      this.range = range;
    }
  }
  class CompletionItem {
    constructor(label, kind) {
      this.label = label;
      this.kind = kind;
    }
  }
  class DocumentSymbol {
    constructor(name, detail, kind, range, selectionRange) {
      this.name = name;
      this.detail = detail;
      this.kind = kind;
      this.range = range;
      this.selectionRange = selectionRange;
      this.children = [];
    }
  }
  class WorkspaceEdit {
    constructor() {
      this.edits = [];
    }
    replace(uri, range, newText, metadata) {
      this.edits.push({ uri, range, newText, metadata });
    }
  }
  const Uri = {
    file: p => ({ scheme: 'file', path: p, fsPath: p, toString: () => `file://${p}` }),
    joinPath: (base, ...parts) => {
      const joined = path.posix.join(base.path, ...parts);
      return { scheme: base.scheme || 'file', path: joined, fsPath: joined, toString: () => `${base.scheme || 'file'}://${joined}` };
    }
  };
  return {
    Position,
    Range,
    Location,
    MarkdownString,
    Hover,
    CompletionItem,
    DocumentSymbol,
    WorkspaceEdit,
    Uri,
    CompletionItemKind: { Reference: 17, Function: 2, Property: 9, Variable: 5 },
    SymbolKind: { Namespace: 2, Constant: 13 },
  };
}

function createMockDocument(text, uriPath = '/workspace/story.ktr') {
  const lines = text.split('\n');
  const vs = createMockVscode();
  return {
    uri: vs.Uri.file(uriPath),
    languageId: 'ktory',
    version: 1,
    isClosed: false,
    lineCount: lines.length,
    getText: () => text,
    lineAt: index => ({
      text: lines[index],
      range: new vs.Range(index, 0, index, lines[index].length),
    }),
  };
}

function applyTextEdits(text, edits) {
  const lines = text.split('\n');
  const lineStarts = [0];
  for (let i = 0; i < lines.length - 1; i++) {
    lineStarts.push(lineStarts[i] + lines[i].length + 1);
  }
  const spans = edits.map(edit => ({
    start: lineStarts[edit.range.start.line] + edit.range.start.character,
    end: lineStarts[edit.range.end.line] + edit.range.end.character,
    newText: edit.newText,
  })).sort((a, b) => b.start - a.start);
  let out = text;
  for (const span of spans) {
    out = out.slice(0, span.start) + span.newText + out.slice(span.end);
  }
  return out;
}

test('WASM inspectDeclarations exports all 13 built-in stage tags and merged project declarations', async () => {
  const { inspectDeclarations } = require('../linter.js');
  const decls = await inspectDeclarations({
    '/game/ktory.tags.json': JSON.stringify({
      tags: {
        sfx: {
          summary: 'Play a sound effect.',
          params: [
            { name: 'clip', type: 'string', required: true, positional: true, summary: 'Audio clip ID.' },
            { name: 'volume', type: 'number', required: false, positional: false, summary: 'Playback gain.' },
          ],
        },
      },
    }),
  }, readerRoot);
  assert.equal(decls.builtins.length, 13);
  const wait = decls.builtins.find(t => t.name === 'wait');
  assert.ok(wait && wait.builtin && wait.summary);
  assert.equal(wait.params[0].name, 'seconds');
  assert.equal(wait.params[0].type, 'number');
  assert.equal(wait.params[0].positional, true);

  const sfx = decls.tags.find(t => t.name === 'sfx');
  assert.ok(sfx && !sfx.builtin);
  assert.equal(sfx.summary, 'Play a sound effect.');
  assert.deepEqual(sfx.params.map(p => [p.name, p.type, p.required, p.positional]), [
    ['clip', 'string', true, true],
    ['volume', 'number', false, false],
  ]);
});

test('commas in parameterized values do not consume outer parameters in completion or hover', () => {
  const { provideCompletionItemsForDocument, provideHoverForDocument } = require('../linter.js');
  const vs = createMockVscode();
  const tagMetadata = { tags: [{ name: 'cue', params: [
    { name: 'location', type: 'parameterized', positional: true },
    { name: 'label', type: 'string', positional: true },
    { name: 'to', type: 'number' },
  ] }] };
  const complete = source => provideCompletionItemsForDocument(
    createMockDocument(source), new vs.Position(0, source.length), { tagMetadata }, vs).map(item => item.label);
  assert.deepEqual(complete('#.cue(point(12, 24), '), ['label', 'to']);
  assert.deepEqual(complete('#.cue(location=point("x,),", to=4), '), ['label', 'to']);
  assert.deepEqual(complete('#.cue(location=point(12, '), []);
  const source = '#.cue(point("(", 24), "name", to=3)';
  const hover = word => provideHoverForDocument(
    createMockDocument(source), new vs.Position(0, source.indexOf(word)), { tagMetadata }, vs);
  assert.match(hover('name').contents.value, /label: string/);
  assert.match(hover('to=').contents.value, /to: number/);
});

test('bundled WASM validates one level of parameterized values independently of Stage', async () => {
  const { getLintRuntime } = require('../linter.js');
  const runtime = await getLintRuntime(readerRoot);
  const files = { '/game/ktory.tags.json': JSON.stringify({ tags: {
    cue: { params: [{ name: 'location', type: 'parameterized', required: true }] }
  } }) };
  const declarations = runtime.inspectDeclarations(files);
  assert.equal(declarations.tags.find(t => t.name === 'cue').params[0].type, 'parameterized');
  const lint = value => runtime.lintWithProjectDeclarations('#.cue(location=' + value + ')', files).scriptDiagnostics;
  assert.deepEqual(lint('point(12, 24)'), []);
  assert.deepEqual(lint('point(label="foo),", x=4)'), []);
  assert.ok(lint('"point(12, 24)"').some(item => item.severity === 2));
  for (const invalid of ['point(other(x=2))', 'point(x=2, X=3)', 'point(x=1']) {
    assert.ok(lint(invalid).some(item => item.severity === 1 && item.line === 1), invalid);
  }
});

test('Stage Standard preset completion and hover respect parent, phase and nested names', () => {
  const { stageCatalog, provideCompletionItemsForDocument, provideHoverForDocument } = require('../linter.js');
  const vs = createMockVscode();
  const tagMetadata = stageCatalog(readerRoot);
  const story = { speakers: [{ id: 'alice', names: { en: 'Alice' } }, { names: { en: 'Unknown' } }] };
  const complete = source => provideCompletionItemsForDocument(
    createMockDocument(source), new vs.Position(0, source.length), { tagMetadata, story }, vs).map(item => item.label);
  assert.ok(complete('#.').includes('portraitEnter'));
  assert.ok(complete('#.').includes('portraitExit'));
  assert.ok(complete('#.portraitEnter(').includes('alice'));
  assert.deepEqual(complete('#.portraitExit(speaker='), ['alice']);
  assert.deepEqual(complete('#.portraitEnter(a, animation='), ['instant', 'fade', 'scale', 'slide', 'jump']);
  assert.deepEqual(complete('#.portraitEnter(a, animation=Slide('), ['from', 'seconds', 'easing']);
  assert.deepEqual(complete('#.portraitExit(a, animation=slide('), ['to', 'seconds', 'easing']);
  assert.deepEqual(complete('#.hideUi(animation=jump(to='), ['left', 'right', 'top', 'bottom']);
  assert.deepEqual(complete('#.showUi(animation=fade(from=1, '), ['to', 'seconds', 'easing']);
  assert.deepEqual(complete('#.portraitEnter(a, animation=slide(from=left), '), ['id', 'side']);
  assert.deepEqual(complete('#.showUi(animation=fade(), '), []);
  assert.deepEqual(complete('#.hideUi(0.3, '), []);
  assert.deepEqual(complete('#.portraitEnter(a, animation=custom('), []);
  assert.deepEqual(complete('#.cue(animation=fade('), []);
  assert.deepEqual(complete('#.portraitEnter(a, animation="fade('), []);
  const source = '#.portraitEnter(a, animation=scale(from=1, to=1.2), side=left)';
  const hover = word => provideHoverForDocument(
    createMockDocument(source), new vs.Position(0, source.indexOf(word)), { tagMetadata }, vs);
  assert.match(hover('scale').contents.value, /Animation preset/);
  assert.match(hover('to=').contents.value, /to: number/);
  assert.match(hover('side').contents.value, /side: string/);
});

test('Stage diagnostics validate scalar presets and structured animations from the current Core projection', async () => {
  const { getLintRuntime, stageCatalog, animationDiagnostics } = require('../linter.js');
  const runtime = await getLintRuntime(readerRoot);
  const metadata = stageCatalog(readerRoot);
  const lint = (source, tags = metadata) => {
    const story = runtime.inspectProject({ 'test.ktr': source }, 'test.ktr');
    return animationDiagnostics(story, tags, readerRoot);
  };
  const source = [
    '#.portraitEnter(a, animation=fade(from=left))',
    '#.portraitExit(a, animation=jump(from=bottom))',
    '#.hideUi(animation=scale(from=1, to=0))',
    '#.showUi(0.1, animation=fade())',
    '#.portraitExit(a, animation=jump(to=bottom))',
    '#.portraitEnter(a, animation=slide(from=left))',
    '#.hideUi(animation=fade(from=0.5, to=1))',
    '#.showUi(animation=custom(amount=1))',
    '#.cue(animation=fade(from=left))',
    '// #.portraitEnter(a, animation=fade(from=left))',
  ].join('\n');
  const warnings = await lint(source);
  assert.deepEqual(warnings.map(item => [item.line, item.column]), [[1, 2], [2, 2], [3, 2], [4, 2]]);
  assert.equal(warnings[0].endColumn, source.indexOf('\n') + 1);
  assert.match(warnings[0].message, /fade\(from\?: number/);
  const scalar = [
    '#.showUi(0.5, animation=fade)',
    '#.hideUi(ANIMATION="fade", seconds=0.3)',
    '#.portraitEnter(hana, animation=123)',
    '#.portraitExit(hana, animation=false)',
    '#.showUi(animation="")',
    '#.portraitEnter(hana, animation=fade)',
    '#.portraitExit(animation=custom)',
    '#.showUi(0.5).hideUi(animation=instant)',
    '#.cue(animation=123)',
    '// #.showUi(0.5, animation=fade)',
    ': example .cue(label=".portraitEnter(hana, animation=123)")',
  ].join('\n');
  const scalarWarnings = await lint(scalar);
  assert.deepEqual(scalarWarnings.map(item => [item.line, item.column]), [[1, 2], [2, 2], [3, 2], [4, 2], [5, 2]]);
  assert.match(scalarWarnings[0].message, /either animation or seconds/);
  assert.match(scalarWarnings[2].message, /Invalid animation/);
  assert.deepEqual(await lint('@tagCheck: off\n' + scalar), []);
  assert.deepEqual(await lint(scalar, { tags: [{ name: 'portraitEnter', openArgs: true }] }), []);
  assert.deepEqual(await lint('@tagCheck: off\n' + source), []);
  assert.deepEqual(await lint(source, { tags: [{ name: 'portraitEnter', openArgs: true }] }), []);
});

test('completion provider suggests speakers, built-in and custom stage tags, tag arguments, and single-file jumps', async () => {
  const {
    getLintRuntime,
    inspectDeclarations,
    provideCompletionItemsForDocument,
  } = require('../linter.js');
  const vs = createMockVscode();
  const runtime = await getLintRuntime(readerRoot);
  const tagMetadata = await inspectDeclarations({
    '/workspace/ktory.tags.json': JSON.stringify({
      tags: {
        sfx: {
          summary: 'Play a sound effect.',
          params: [
            { name: 'clip', type: 'string', required: true, positional: true, summary: 'Audio clip ID.' },
            { name: 'volume', type: 'number', required: false, positional: false, summary: 'Playback gain.' },
          ],
        },
      },
    }),
  }, readerRoot);

  const source = [
    '@speaker alice: zh="爱丽丝" | en="Alice"',
    '-> ',
    'al',
    'alice: Hello .',
    '#.sfx(',
    '#.sfx("bell.ogg", ',
    '#',
    '// .wait',
    ': example.com',
    '=== Intro ===',
    '  alice: Welcome.',
    '=== Ending ===',
    '  : Fin.',
  ].join('\n');
  const doc = createMockDocument(source);
  const story = { current: 'story.ktr', sources: { 'story.ktr': source }, ...runtime.inspectProject({ 'story.ktr': source }, 'story.ktr') };

  // 1. Single-file jump completion after '-> '
  const jumpItems = provideCompletionItemsForDocument(doc, new vs.Position(1, 3), { story, tagMetadata }, vs);
  assert.deepEqual(jumpItems.map(i => i.label).sort(), ['Ending', 'Intro']);

  // 2. Speaker completion at line start
  const speakerItems = provideCompletionItemsForDocument(doc, new vs.Position(2, 2), { story, tagMetadata }, vs);
  assert.equal(speakerItems.length, 1);
  assert.equal(speakerItems[0].label, 'alice');
  assert.equal(speakerItems[0].insertText, 'alice: ');
  assert.match(speakerItems[0].detail, /爱丽丝/);

  // 3. Stage tag completion after '.' on a dialogue line
  const dotItems = provideCompletionItemsForDocument(doc, new vs.Position(3, 14), { story, tagMetadata }, vs);
  assert.ok(dotItems.some(i => i.label === 'wait' && i.documentation.value.includes('Pause presentation')));
  assert.ok(dotItems.some(i => i.label === 'sfx' && i.documentation.value.includes('Play a sound effect.')));

  // 4. Tag argument completion inside '#.sfx('
  const argItems = provideCompletionItemsForDocument(doc, new vs.Position(4, 6), { story, tagMetadata }, vs);
  assert.deepEqual(argItems.map(i => i.label), ['clip', 'volume']);
  assert.equal(argItems[0].insertText, 'clip=');
  assert.match(argItems[0].detail, /string.*required.*positional/);

  // 5. After providing positional arg, only remaining named arg is suggested
  const afterFirstArg = provideCompletionItemsForDocument(doc, new vs.Position(5, 18), { story, tagMetadata }, vs);
  assert.deepEqual(afterFirstArg.map(i => i.label), ['volume']);

  // 6. Trigger on '#' at line start inserts '.tagName'
  const hashItems = provideCompletionItemsForDocument(doc, new vs.Position(6, 1), { story, tagMetadata }, vs);
  assert.ok(hashItems.some(i => i.label === 'sfx' && i.insertText === '.sfx'));

  // 7. Negative cases: comments and prose dots do not suggest stage tags
  assert.deepEqual(provideCompletionItemsForDocument(doc, new vs.Position(7, 8), { story, tagMetadata }, vs), []);
  assert.deepEqual(provideCompletionItemsForDocument(doc, new vs.Position(8, 10), { story, tagMetadata }, vs), []);
});

test('hover provider documents built-in tags, custom tags, parameters, speakers, and jump targets', async () => {
  const {
    getLintRuntime,
    inspectDeclarations,
    provideHoverForDocument,
  } = require('../linter.js');
  const vs = createMockVscode();
  const runtime = await getLintRuntime(readerRoot);
  const tagMetadata = await inspectDeclarations({
    '/workspace/ktory.tags.json': JSON.stringify({
      tags: {
        sfx: {
          summary: 'Play a sound effect.',
          params: [
            { name: 'clip', type: 'string', required: true, positional: true, summary: 'Audio clip ID.' },
            { name: 'volume', type: 'number', required: false, positional: false, summary: 'Playback gain.' },
          ],
        },
      },
    }),
  }, readerRoot);

  const source = [
    '@speaker alice: zh="爱丽丝" | en="Alice"',
    'alice: Hello .wait(1.5).sfx("bell.ogg", volume=0.8)',
    '-> Scene',
    '=== Scene ===',
    '  : Inside.',
  ].join('\n');
  const doc = createMockDocument(source);
  const story = { current: 'story.ktr', sources: { 'story.ktr': source }, ...runtime.inspectProject({ 'story.ktr': source }, 'story.ktr') };

  // Built-in tag hover (.wait)
  const waitHover = provideHoverForDocument(doc, new vs.Position(1, 15), { story, tagMetadata }, vs);
  assert.ok(waitHover);
  assert.match(waitHover.contents.value, /\.wait\(seconds\?: number\)/);
  assert.match(waitHover.contents.value, /Pause presentation/);

  // Custom tag hover (.sfx)
  const sfxHover = provideHoverForDocument(doc, new vs.Position(1, 25), { story, tagMetadata }, vs);
  assert.ok(sfxHover);
  assert.match(sfxHover.contents.value, /Play a sound effect\./);
  assert.match(sfxHover.contents.value, /clip.*required/);

  // Named parameter hover (volume)
  const paramHover = provideHoverForDocument(doc, new vs.Position(1, 42), { story, tagMetadata }, vs);
  assert.ok(paramHover);
  assert.match(paramHover.contents.value, /volume: number/);
  assert.match(paramHover.contents.value, /Playback gain\./);

  // Positional parameter hover ("bell.ogg")
  const posHover = provideHoverForDocument(doc, new vs.Position(1, 30), { story, tagMetadata }, vs);
  assert.ok(posHover);
  assert.match(posHover.contents.value, /clip: string \(required, positional\)/);

  // Speaker hover on dialogue line
  const speakerHover = provideHoverForDocument(doc, new vs.Position(1, 2), { story, tagMetadata }, vs);
  assert.ok(speakerHover);
  assert.match(speakerHover.contents.value, /爱丽丝/);
  assert.match(speakerHover.contents.value, /Alice/);

  // Jump target hover
  const jumpHover = provideHoverForDocument(doc, new vs.Position(2, 4), { story, tagMetadata }, vs);
  assert.ok(jumpHover);
  assert.match(jumpHover.contents.value, /Scene/);
  assert.match(jumpHover.contents.value, /lines 4–5/);
});

test('outline, definition, references, and rename work across single-file and multi-file scripts without corrupting prose or comments', async () => {
  const {
    getLintRuntime,
    provideDocumentSymbolsForDocument,
    provideDefinitionForDocument,
    provideReferencesForDocument,
    prepareRenameForDocument,
    provideRenameEditsForDocument,
  } = require('../linter.js');
  const vs = createMockVscode();
  const runtime = await getLintRuntime(readerRoot);
  const folderUri = vs.Uri.file('/workspace');

  const files = {
    '_project.ktr': '@speaker hero: zh="勇者" | en="Hero"\n',
    'main.ktr': [
      '@speaker alice: zh="爱丽丝" | en="Alice"',
      'alice: Scene is mentioned in prose.',
      '// alice: comment and Scene comment',
      'hero: Starting now.',
      '-> Scene',
      '=== Scene ===',
      '  alice: Inside Scene.',
      '  #.track(source="Scene")',
      '  => chapter.ktr#Market',
    ].join('\n'),
    'chapter.ktr': [
      '=== Market ===',
      '  hero: At the market.',
      '  -> main.ktr#Scene',
    ].join('\n'),
  };
  const doc = createMockDocument(files['main.ktr'], '/workspace/main.ktr');
  const story = { current: 'main.ktr', sources: files, ...runtime.inspectProject(files, 'main.ktr') };

  // 1. Document Outline lists local @speaker and local === Section === with accurate ranges
  const symbols = provideDocumentSymbolsForDocument(doc, story, vs);
  assert.deepEqual(symbols.map(s => s.name), ['@speaker alice', 'Scene']);
  assert.equal(symbols[0].range.start.line, 0);
  assert.equal(symbols[1].range.start.line, 5);
  assert.equal(symbols[1].range.end.line, 8);

  // 2. Go to Definition for single-file jump, local speaker, and inherited _project.ktr speaker
  const jumpDefs = provideDefinitionForDocument(doc, new vs.Position(4, 5), story, folderUri, vs);
  assert.equal(jumpDefs.length, 1);
  assert.equal(jumpDefs[0].uri.path, '/workspace/main.ktr');
  assert.equal(jumpDefs[0].range.start.line, 5);

  const localSpeakerDefs = provideDefinitionForDocument(doc, new vs.Position(1, 2), story, folderUri, vs);
  assert.equal(localSpeakerDefs[0].uri.path, '/workspace/main.ktr');
  assert.equal(localSpeakerDefs[0].range.start.line, 0);

  const sharedSpeakerDefs = provideDefinitionForDocument(doc, new vs.Position(3, 1), story, folderUri, vs);
  assert.equal(sharedSpeakerDefs[0].uri.path, '/workspace/_project.ktr');
  assert.equal(sharedSpeakerDefs[0].range.start.line, 0);

  // 3. Find References for 'Scene' spans main.ktr (decl, jump, track) + chapter.ktr (cross-file jump)
  const sceneRefs = provideReferencesForDocument(doc, new vs.Position(5, 5), story, folderUri, true, vs);
  assert.equal(sceneRefs.length, 4);
  assert.deepEqual(sceneRefs.map(r => [r.uri.path, r.range.start.line]), [
    ['/workspace/chapter.ktr', 2],
    ['/workspace/main.ktr', 5],
    ['/workspace/main.ktr', 4],
    ['/workspace/main.ktr', 7],
  ]);

  // 4. Rename 'Scene' -> 'Plaza' updates all references across files, leaving prose and comments untouched
  const preparedSection = prepareRenameForDocument(doc, new vs.Position(4, 5), story, vs);
  assert.equal(preparedSection.placeholder, 'Scene');
  const sectionRename = provideRenameEditsForDocument(doc, new vs.Position(4, 5), 'Plaza', story, folderUri, vs);
  assert.ok(sectionRename.edits.every(e => e.metadata?.needsConfirmation === true), 'cross-file rename should require preview confirmation');
  const mainAfterSection = applyTextEdits(
    files['main.ktr'],
    sectionRename.edits.filter(e => e.uri.path === '/workspace/main.ktr')
  );
  const chapterAfterSection = applyTextEdits(
    files['chapter.ktr'],
    sectionRename.edits.filter(e => e.uri.path === '/workspace/chapter.ktr')
  );
  assert.ok(mainAfterSection.includes('alice: Scene is mentioned in prose.'), 'prose must not be corrupted');
  assert.ok(mainAfterSection.includes('// alice: comment and Scene comment'), 'comments must not be corrupted');
  assert.ok(mainAfterSection.includes('-> Plaza'));
  assert.ok(mainAfterSection.includes('=== Plaza ==='));
  assert.ok(mainAfterSection.includes('#.track(source="Plaza")'));
  assert.ok(chapterAfterSection.includes('-> main.ktr#Plaza'));

  // Invalid section rename is rejected
  assert.throws(() => provideRenameEditsForDocument(doc, new vs.Position(4, 5), 'bad name', story, folderUri, vs));
  assert.throws(() => provideRenameEditsForDocument(doc, new vs.Position(4, 5), 'end', story, folderUri, vs));

  // 5. Rename speaker 'alice' -> 'elena' updates @speaker and dialogue lines, leaving comments and display text untouched
  const speakerRename = provideRenameEditsForDocument(doc, new vs.Position(1, 2), 'elena', story, folderUri, vs);
  assert.ok(speakerRename.edits.every(e => !e.metadata?.needsConfirmation), 'single-file rename should apply without preview confirmation');
  const mainAfterSpeaker = applyTextEdits(
    files['main.ktr'],
    speakerRename.edits.filter(e => e.uri.path === '/workspace/main.ktr')
  );
  assert.ok(mainAfterSpeaker.includes('@speaker elena: zh="爱丽丝" | en="Alice"'));
  assert.ok(mainAfterSpeaker.includes('elena: Scene is mentioned in prose.'));
  assert.ok(mainAfterSpeaker.includes('  elena: Inside Scene.'));
  assert.ok(mainAfterSpeaker.includes('// alice: comment and Scene comment'), 'speaker in comment must not be renamed');
});

test('rename rejects duplicate sections and speaker alias collisions, preserves unrelated/shadowed scopes, and marks cross-file edits for preview', async () => {
  const {
    getLintRuntime,
    provideRenameEditsForDocument,
    provideHoverForDocument,
    inspectDeclarations,
  } = require('../linter.js');
  const vs = createMockVscode();
  const runtime = await getLintRuntime(readerRoot);
  const folderUri = vs.Uri.file('/workspace');

  const files = {
    '_project.ktr': [
      '@speaker hero: en="Hero"',
      '@speaker mentor: en="Mentor"',
    ].join('\n'),
    'main.ktr': [
      '@speaker alice: en="Alice"',
      '@speaker bob: en="Bob"',
      'alice: Visiting Scene today.',
      'hero: Ready for Scene.',
      '// hero: comment and -> Scene and === Scene ===',
      "alice: '''hero: raw line -> Scene === Scene ==='''",
      ": '''",
      '=== Scene ===',
      '-> Scene',
      'hero: multiline raw speaker',
      "'''",
      '-> Scene',
      '=== Scene ===',
      '  alice: Inside Scene.',
      '  #.track(source="Scene")',
      '=== Plaza ===',
      '  bob: Already at Plaza.',
    ].join('\n'),
    'chapter.ktr': [
      '=== Intro ===',
      '  hero: Heading to main Scene.',
      '  // hero: chapter comment -> main.ktr#Scene',
      "  hero: '''-> main.ktr#Scene and hero: raw'''",
      '  -> main.ktr#Scene',
    ].join('\n'),
    'shadow.ktr': [
      '@speaker hero: en="Local Shadow Hero"',
      '=== Scene ===',
      '  hero: Shadowed local hero and local Scene.',
      '  -> Scene',
    ].join('\n'),
    'unrelated.ktr': [
      '@speaker guide: en="Local Guide"',
      '=== Courtyard ===',
      '  guide: Unrelated local scope.',
    ].join('\n'),
  };

  const mainDoc = createMockDocument(files['main.ktr'], '/workspace/main.ktr');
  const mainStory = { current: 'main.ktr', sources: files, ...runtime.inspectProject(files, 'main.ktr') };

  // 1. Duplicate section collision in main.ktr (exact and case-insensitive)
  assert.throws(
    () => provideRenameEditsForDocument(mainDoc, new vs.Position(12, 5), 'Plaza', mainStory, folderUri, vs),
    /Cannot rename section 'Scene' to 'Plaza'.*already exists in 'main\.ktr'/
  );
  assert.throws(
    () => provideRenameEditsForDocument(mainDoc, new vs.Position(11, 4), 'plaza', mainStory, folderUri, vs),
    /Cannot rename section 'Scene' to 'plaza'.*already exists in 'main\.ktr'/
  );

  // 2. Local speaker alias collision in main.ktr (alice -> bob)
  assert.throws(
    () => provideRenameEditsForDocument(mainDoc, new vs.Position(0, 10), 'bob', mainStory, folderUri, vs),
    /Cannot rename speaker 'alice' to 'bob'.*already declared in 'main\.ktr'/
  );

  // 3. Local declaration would capture references to speaker inherited from _project.ktr (alice -> hero)
  assert.throws(
    () => provideRenameEditsForDocument(mainDoc, new vs.Position(0, 10), 'hero', mainStory, folderUri, vs),
    /Cannot rename speaker 'alice' to 'hero'.*capture references to speaker 'hero' inherited from '_project\.ktr'/
  );

  // 4. Local declaration colliding with unused inherited _project.ktr speaker (alice -> mentor)
  assert.throws(
    () => provideRenameEditsForDocument(mainDoc, new vs.Position(0, 10), 'mentor', mainStory, folderUri, vs),
    /Cannot rename speaker 'alice' to 'mentor'.*inherited from '_project\.ktr'/
  );

  // 5. Inherited _project.ktr speaker rename colliding with another _project.ktr speaker (hero -> mentor)
  assert.throws(
    () => provideRenameEditsForDocument(mainDoc, new vs.Position(3, 1), 'mentor', mainStory, folderUri, vs),
    /Cannot rename speaker 'hero' to 'mentor'.*already declared in '_project\.ktr'/
  );

  // 6. Inherited _project.ktr speaker rename colliding with local speaker in an affected file (hero -> alice)
  assert.throws(
    () => provideRenameEditsForDocument(mainDoc, new vs.Position(3, 1), 'alice', mainStory, folderUri, vs),
    /Cannot rename speaker 'hero' to 'alice'.*local speaker 'alice' in 'main\.ktr'.*capture/
  );

  // 7. Valid cross-file section rename (Scene -> Courtyard):
  //    - reviewable in VS Code rename preview (needsConfirmation: true)
  //    - updates main.ktr and chapter.ktr
  //    - leaves comments, raw blocks, shadow.ktr's local Scene, and unrelated.ktr's Courtyard untouched
  const sectionRename = provideRenameEditsForDocument(mainDoc, new vs.Position(12, 5), 'Courtyard', mainStory, folderUri, vs);
  assert.ok(sectionRename.edits.length > 0);
  assert.ok(sectionRename.edits.every(e => e.metadata?.needsConfirmation === true && /Rename section 'Scene' to 'Courtyard'/.test(e.metadata.label)));
  assert.equal(sectionRename.edits.filter(e => e.uri.path === '/workspace/shadow.ktr').length, 0, 'unrelated local Scene in shadow.ktr must stay untouched');
  assert.equal(sectionRename.edits.filter(e => e.uri.path === '/workspace/unrelated.ktr').length, 0, 'unrelated Courtyard in unrelated.ktr must stay untouched');

  const mainAfterSection = applyTextEdits(
    files['main.ktr'],
    sectionRename.edits.filter(e => e.uri.path === '/workspace/main.ktr')
  );
  const chapterAfterSection = applyTextEdits(
    files['chapter.ktr'],
    sectionRename.edits.filter(e => e.uri.path === '/workspace/chapter.ktr')
  );
  assert.ok(mainAfterSection.includes('-> Courtyard'));
  assert.ok(mainAfterSection.includes('=== Courtyard ==='));
  assert.ok(mainAfterSection.includes('#.track(source="Courtyard")'));
  assert.ok(mainAfterSection.includes('alice: Visiting Scene today.'), 'prose must remain intact');
  assert.ok(mainAfterSection.includes('// hero: comment and -> Scene and === Scene ==='), 'comments must remain intact');
  assert.ok(mainAfterSection.includes("alice: '''hero: raw line -> Scene === Scene ==='''"), 'inline raw block must remain intact');
  assert.ok(mainAfterSection.includes(": '''\n=== Scene ===\n-> Scene\nhero: multiline raw speaker\n'''"), 'multiline raw block must remain intact');
  assert.ok(chapterAfterSection.includes('  -> main.ktr#Courtyard'));
  assert.ok(chapterAfterSection.includes('  // hero: chapter comment -> main.ktr#Scene'), 'chapter comments must remain intact');
  assert.ok(chapterAfterSection.includes("  hero: '''-> main.ktr#Scene and hero: raw'''"), 'chapter raw blocks must remain intact');

  // 8. Valid cross-file inherited speaker rename (hero -> guide):
  //    - unrelated.ktr declares local 'guide' and never uses 'hero', so it stays untouched
  //    - shadow.ktr shadows 'hero' locally, so its declaration & references stay untouched
  //    - edits across _project.ktr, main.ktr, and chapter.ktr are marked for rename preview
  const heroRename = provideRenameEditsForDocument(mainDoc, new vs.Position(3, 1), 'guide', mainStory, folderUri, vs);
  assert.ok(heroRename.edits.every(e => e.metadata?.needsConfirmation === true && /Rename speaker 'hero' to 'guide'/.test(e.metadata.label)));
  assert.equal(heroRename.edits.filter(e => e.uri.path === '/workspace/shadow.ktr').length, 0, 'shadowed hero in shadow.ktr must stay untouched');
  assert.equal(heroRename.edits.filter(e => e.uri.path === '/workspace/unrelated.ktr').length, 0, 'unrelated local guide in unrelated.ktr must stay untouched');

  const projectAfterHero = applyTextEdits(
    files['_project.ktr'],
    heroRename.edits.filter(e => e.uri.path === '/workspace/_project.ktr')
  );
  const mainAfterHero = applyTextEdits(
    files['main.ktr'],
    heroRename.edits.filter(e => e.uri.path === '/workspace/main.ktr')
  );
  const chapterAfterHero = applyTextEdits(
    files['chapter.ktr'],
    heroRename.edits.filter(e => e.uri.path === '/workspace/chapter.ktr')
  );
  assert.ok(projectAfterHero.includes('@speaker guide: en="Hero"'));
  assert.ok(mainAfterHero.includes('guide: Ready for Scene.'));
  assert.ok(mainAfterHero.includes('// hero: comment and -> Scene and === Scene ==='), 'comment speaker must remain intact');
  assert.ok(mainAfterHero.includes("alice: '''hero: raw line -> Scene === Scene ==='''"), 'raw block speaker must remain intact');
  assert.ok(mainAfterHero.includes(": '''\n=== Scene ===\n-> Scene\nhero: multiline raw speaker\n'''"), 'multiline raw block speaker must remain intact');
  assert.ok(chapterAfterHero.includes('  guide: Heading to main Scene.'));
  assert.ok(chapterAfterHero.includes("  guide: '''-> main.ktr#Scene and hero: raw'''"), 'raw block text inside dialogue must remain intact');

  // 9. Chained argumentless tag hover (.reset.wait(1)) works while prose dot (example.com) stays null
  const tagMetadata = await inspectDeclarations(null, readerRoot);
  const hoverSource = [
    'alice: Hello .reset.wait(1)',
    ': Visit example.com today.',
  ].join('\n');
  const hoverDoc = createMockDocument(hoverSource);
  const hoverStory = { current: 'story.ktr', sources: { 'story.ktr': hoverSource }, ...runtime.inspectProject({ 'story.ktr': hoverSource }, 'story.ktr') };
  const chainedHover = provideHoverForDocument(hoverDoc, new vs.Position(0, 21), { story: hoverStory, tagMetadata }, vs);
  assert.ok(chainedHover && chainedHover.contents.value.includes('Pause presentation'), 'chained tag .wait after .reset should produce hover');
  const proseDotHover = provideHoverForDocument(hoverDoc, new vs.Position(1, 16), { story: hoverStory, tagMetadata }, vs);
  assert.equal(proseDotHover, null, 'prose dot should not produce tag hover');
});

test('registerLinter registers all language providers and enables single-file navigation without regressing diagnostics', async () => {
  const Module = require('node:module');
  const vs = createMockVscode();
  const registered = {};
  const diagMap = new Map();
  const noopEvent = () => ({ dispose() {} });
  const mockVscode = {
    ...vs,
    DiagnosticSeverity: { Error: 0, Warning: 1, Information: 2, Hint: 3 },
    Diagnostic: class Diagnostic {
      constructor(range, message, severity) {
        this.range = range;
        this.message = message;
        this.severity = severity;
      }
    },
    CodeActionKind: { QuickFix: 'quickfix' },
    RelativePattern: class RelativePattern {
      constructor(base, pattern) { Object.assign(this, { base, pattern }); }
    },
    l10n: { t: msg => msg },
    languages: {
      createDiagnosticCollection: () => ({
        set: (uri, items) => diagMap.set(uri.toString(), items),
        get: uri => diagMap.get(uri.toString()) || [],
        delete: uri => diagMap.delete(uri.toString()),
        clear: () => diagMap.clear(),
        dispose() {},
      }),
      registerDefinitionProvider: (_sel, provider) => { registered.definition = provider; return { dispose() {} }; },
      registerCompletionItemProvider: (_sel, provider, ...triggers) => {
        registered.completion = provider;
        registered.completionTriggers = triggers;
        return { dispose() {} };
      },
      registerHoverProvider: (_sel, provider) => { registered.hover = provider; return { dispose() {} }; },
      registerDocumentSymbolProvider: (_sel, provider) => { registered.symbols = provider; return { dispose() {} }; },
      registerReferenceProvider: (_sel, provider) => { registered.references = provider; return { dispose() {} }; },
      registerRenameProvider: (_sel, provider) => { registered.rename = provider; return { dispose() {} }; },
      registerCodeActionsProvider: (_sel, provider) => { registered.codeActions = provider; return { dispose() {} }; },
    },
    workspace: {
      workspaceFolders: [],
      textDocuments: [],
      getWorkspaceFolder: () => undefined,
      onDidChangeWorkspaceFolders: noopEvent,
      onDidOpenTextDocument: noopEvent,
      onDidChangeTextDocument: noopEvent,
      onDidSaveTextDocument: noopEvent,
      onDidCloseTextDocument: noopEvent,
    },
  };

  const originalLoad = Module._load;
  Module._load = function (request, parent, isMain) {
    if (request === 'vscode') return mockVscode;
    return originalLoad.apply(this, arguments);
  };
  let subscriptions = [];
  try {
    delete require.cache[require.resolve('../linter.js')];
    const { registerLinter } = require('../linter.js');
    const context = {
      extensionUri: { fsPath: extensionRoot },
      subscriptions,
    };
    const linter = registerLinter(context, null, 'ktory');

    assert.deepEqual(registered.completionTriggers, ['.', '(', ',', ':', '/', '#', '=']);
    assert.ok(registered.definition && registered.hover && registered.symbols && registered.references && registered.rename);

    const doc = createMockDocument([
      '@speaker alice: en="Alice"',
      'alice: Hello .wait(1)',
      '-> Local',
      '=== Local ===',
      '  alice: Arrived.',
      '=== Unused ===',
      '  : Never reached.',
    ].join('\n'), '/standalone/single.ktr');

    await linter.runLint(doc);
    // Single-file lint still reports KTR_W002 for unreferenced section.
    assert.ok(diagMap.get(doc.uri.toString()).some(d => d.code === 'KTR_W002'));

    const defs = await registered.definition.provideDefinition(doc, new vs.Position(2, 4));
    assert.equal(defs.length, 1);
    assert.equal(defs[0].range.start.line, 3);

    const hover = await registered.hover.provideHover(doc, new vs.Position(1, 15));
    assert.ok(hover && hover.contents.value.includes('Pause presentation'));

    const outline = await registered.symbols.provideDocumentSymbols(doc);
    assert.deepEqual(outline.map(s => s.name), ['@speaker alice', 'Local', 'Unused']);

    const refs = await registered.references.provideReferences(doc, new vs.Position(3, 5), { includeDeclaration: true });
    assert.equal(refs.length, 2);

    const edit = await registered.rename.provideRenameEdits(doc, new vs.Position(3, 5), 'Target');
    assert.equal(edit.edits.length, 2);
  } finally {
    for (const item of subscriptions) item.dispose?.();
    Module._load = originalLoad;
    delete require.cache[require.resolve('../linter.js')];
  }
});
