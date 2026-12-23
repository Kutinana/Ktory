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
