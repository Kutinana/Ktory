import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';

const site = fileURLToPath(new URL('../../artifacts/reader/wwwroot/', import.meta.url));
const mime = {
  '.html': 'text/html', '.js': 'text/javascript', '.mjs': 'text/javascript',
  '.css': 'text/css', '.json': 'application/json', '.wasm': 'application/wasm',
  '.png': 'image/png', '.webp': 'image/webp', '.mp3': 'audio/mpeg',
};
const server = createServer(async (request, response) => {
  const pathname = new URL(request.url, 'http://127.0.0.1').pathname;
  const asset = join(site, pathname === '/' ? 'index.html' : pathname);
  try {
    const bytes = await readFile(asset);
    response.writeHead(200, { 'Content-Type': mime[extname(asset)] || 'application/octet-stream' });
    response.end(bytes);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise((ready, reject) => server.once('error', reject).listen(0, '127.0.0.1', ready));
let browser;
try {
  browser = await chromium.launch({ channel: 'chrome' });
  const page = await browser.newPage();
  const base = `http://127.0.0.1:${server.address().port}`;
  const requests = [];
  const errors = [];
  page.on('request', request => {
    if (request.url().startsWith(base)) requests.push(new URL(request.url()).pathname);
  });
  page.on('pageerror', error => errors.push(error.message));
  await page.route('https://**', route => route.abort());
  await page.goto(base, { waitUntil: 'networkidle' });
  await page.waitForFunction(() => Boolean(window.KtoryWasm));
  assert.deepEqual(await page.evaluate(() =>
    window.KtoryWasm.lintSample('#.hideUi(0.25).playBgm(theme,0.7,false).portrait(a,left,0,1,1)')), []);
  assert.ok(requests.includes('/ktory_wasm.wasm'));
  assert.deepEqual(requests.filter(path => path.startsWith('/highlighting/') && !path.endsWith('/colors.css')), []);

  const primary = page.locator('#primaryLanguage');
  const secondary = page.locator('#secondaryLanguage');
  assert.equal(await primary.inputValue(), '');
  const desktop = page.viewportSize();
  for (const width of [320, 700, 701, 921, 1141]) {
    await page.setViewportSize({ width, height: 700 });
    assert.ok(await page.locator('.top-nav').evaluate(nav => nav.scrollWidth <= nav.clientWidth), `toolbar at ${width}px`);
  }
  await page.setViewportSize(desktop);
  await page.locator('[data-locale="zh"]').click();
  assert.equal(await primary.inputValue(), '', 'switching the UI leaves the story in Auto');
  await primary.selectOption('en');
  await secondary.selectOption('ja');
  await page.reload({ waitUntil: 'networkidle' });
  assert.equal(await page.locator('html').getAttribute('lang'), 'zh-CN');
  assert.equal(await primary.inputValue(), 'en');
  assert.equal(await secondary.inputValue(), 'ja');
  await primary.selectOption('');
  await secondary.selectOption('');
  await page.locator('[data-locale="en"]').click();

  await page.locator('#btnPortalWrite').click();
  await page.locator('.highlight-ready').waitFor();
  await page.locator('#scriptInput').fill('@defaultLang: en\n=== Intro ===\n  : Hello, Reader!');
  await page.waitForFunction(() => document.querySelector('#scriptHighlight').textContent.includes('Hello, Reader!'));
  assert.ok(await page.locator('#scriptHighlight [class^="ktr-"]').count());
  await page.locator('#btnCloseEditor').click();
  await page.locator('#btnToggleEditor').click();
  await page.locator('#scriptInput').fill(': Startup works.');
  await page.locator('#btnRunScript').click();
  await page.waitForFunction(() => document.body.innerText.includes('Startup works.'));
  assert.equal(await page.locator('#dockLocaleTag').textContent(), 'RAW');
  assert.equal(requests.filter(path => path === '/highlighting/onig.wasm').length, 1);

  await page.evaluate(() => {
    const play = HTMLMediaElement.prototype.play;
    HTMLMediaElement.prototype.play = function () {
      window.lastReaderAudio = this;
      return play.call(this);
    };
  });
  await page.evaluate(() => startSession([
    '@defaultLang: en',
    '@speaker actor: en="Actor"',
    '  .portrait(hakumei, left)',
    '#.playBgm("phosphorescence.mp3", volume=0.6, loop=true)',
    'actor: On stage. .clock(name=music,source=music.position).resetClock(music).wait',
    '  @ja: 舞台です。',
    ': Backstage. .portrait(phos, right).wait',
  ].join('\n'), 'en'));
  const leftPortrait = page.locator('[data-stage="left"] img');
  await leftPortrait.waitFor();
  assert.match(await leftPortrait.getAttribute('src'), /\/portraits\/hakumei\.webp$/);
  await page.waitForFunction(() => window.lastReaderAudio?.currentTime > 0);
  assert.equal(await page.evaluate(() => window.lastReaderAudio.loop), true);
  await page.evaluate(() => {
    window.firstPortrait = document.querySelector('[data-stage="left"] img');
    window.firstReaderAudio = window.lastReaderAudio;
  });
  await primary.selectOption('ja');
  await page.waitForFunction(() => document.getElementById('dockLocaleTag').textContent === 'JA');
  assert.equal(await page.locator('html').getAttribute('lang'), 'en');
  await primary.selectOption('');
  await page.waitForFunction(() => document.getElementById('dockLocaleTag').textContent === 'EN');
  assert.equal(await primary.inputValue(), '', 'reported script default leaves Auto selected');
  assert.equal(await page.evaluate(() => window.firstPortrait === document.querySelector('[data-stage="left"] img') &&
    window.firstReaderAudio === window.lastReaderAudio), true, 'language refresh retains the stage and playing audio');
  await page.waitForFunction(() => {
    const timing = multiTrackReader.interactiveLane(true)?.state.timing;
    return timing?.phase === 'holding' && timing.canClick;
  });
  await page.mouse.click(350, 225);
  const rightPortrait = page.locator('[data-stage="right"] img');
  await rightPortrait.waitFor();
  assert.match(await rightPortrait.getAttribute('src'), /\/portraits\/phos\.webp$/);
  await leftPortrait.waitFor({ state: 'detached' });
  assert.ok(requests.includes('/web-stage/stage-renderer.js'));
  assert.ok(requests.includes('/web-stage/standard_tags.json'));

  // Real WASM delivery, including resolved @speaker defaults on the directive.
  await page.evaluate(() => startSession([
    '@defaultLang: en',
    '@speaker actor: en="Actor"',
    '  .portrait(hakumei, left)',
    '@speaker other: en="Other"',
    '  .portrait(phos, right)',
    '#.portraitEnter(actor, animation=fade(from=0.3, to=0.8)).portraitEnter(other, animation=instant)',
    'actor: Hello.',
    ': Interlude.',
    'other: Reply.',
    '#.portraitExit(other, animation=instant)',
    ': Alone.',
  ].join('\n'), 'en'));
  async function expectCast(words, left, right) {
    await page.waitForFunction(text => {
      const timing = multiTrackReader.interactiveLane(true)?.state.timing;
      return timing?.phase === 'holding' && timing.canClick && document.querySelector('#storyStream').textContent.includes(text);
    }, words);
    assert.deepEqual(await page.evaluate(() => ['left', 'right'].map(side =>
      document.querySelector(`[data-stage="${side}"] img`)?.style.filter ?? null)), [left, right]);
  }
  const dim = 'brightness(0.8)';
  await expectCast('Hello.', '', dim);
  assert.equal(await page.locator('[data-stage="left"]').evaluate(element => element.style.opacity), '0.8');
  await page.mouse.click(350, 225);
  await expectCast('Interlude.', dim, dim);
  await page.mouse.click(350, 225);
  await expectCast('Reply.', dim, '');
  await page.mouse.click(350, 225);
  await expectCast('Alone.', dim, null);

  // Standalone Web Reader must sanitize rich text by default with window.ktoryReaderHost undefined.
  assert.equal(await page.evaluate(() => window.ktoryReaderHost), undefined);
  await secondary.selectOption('ja');
  await page.evaluate(() => startSession([
    '@defaultLang: en',
    ': Hello <b>bold</b> <i>italic</i> <.ruby("ひかり")>光</.ruby> <span data-ktory-xss-marker="injected" onclick="window.__xss=1">world</span><img src=x onerror="window.__xss=2"><script>window.__xss=3</script>',
    '  @ja: こんにちは <span data-ktory-xss-secondary="injected">世界</span><svg onload="window.__xss=4"></svg>',
  ].join('\n'), 'en'));
  await page.waitForFunction(() => document.querySelector('#storyStream')?.textContent.includes('Hello'));
  await page.waitForFunction(() => {
    const timing = multiTrackReader.interactiveLane(true)?.state.timing;
    return timing?.phase === 'holding' && timing.canClick;
  });
  const sanitization = await page.evaluate(() => ({
    text: document.querySelector('#storyStream')?.textContent || '',
    primaryMarker: document.querySelector('#storyStream [data-ktory-xss-marker="injected"]'),
    secondaryMarker: document.querySelector('#storyStream [data-ktory-xss-secondary="injected"]'),
    bold: document.querySelector('#storyStream b')?.textContent,
    italic: document.querySelector('#storyStream i')?.textContent,
    ruby: document.querySelector('#storyStream ruby rt')?.textContent,
    xssFlag: window.__xss ?? null,
    csp: document.querySelector('meta[http-equiv="Content-Security-Policy"]')?.getAttribute('content') || '',
  }));
  assert.ok(sanitization.text.includes('Hello') && sanitization.text.includes('world'));
  assert.ok(sanitization.text.includes('こんにちは') && sanitization.text.includes('世界'));
  assert.equal(sanitization.primaryMarker, null);
  assert.equal(sanitization.secondaryMarker, null);
  assert.equal(sanitization.bold, 'bold');
  assert.equal(sanitization.italic, 'italic');
  assert.equal(sanitization.ruby, 'ひかり');
  assert.equal(sanitization.xssFlag, null);
  assert.match(sanitization.csp, /object-src 'none'/);
  assert.match(sanitization.csp, /base-uri 'none'/);
  assert.match(sanitization.csp, /script-src-attr 'none'/);

  assert.deepEqual(errors, []);
  console.log(`Reader shared stage, audio, language refresh, and deferred editor highlighting passed in Chrome ${browser.version()}.`);
} finally {
  try { await browser?.close(); }
  finally { await new Promise(resolve => server.close(resolve)); }
}
