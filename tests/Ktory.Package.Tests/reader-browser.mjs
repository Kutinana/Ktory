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
  '.png': 'image/png', '.webp': 'image/webp',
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
  assert.ok(requests.includes('/ktory_wasm.wasm'));
  assert.deepEqual(requests.filter(path => path.startsWith('/highlighting/') && !path.endsWith('/colors.css')), []);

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
  assert.equal(requests.filter(path => path === '/highlighting/onig.wasm').length, 1);
  assert.deepEqual(errors, []);
  console.log(`Reader playback and deferred editor highlighting passed in Chrome ${browser.version()}.`);
} finally {
  try { await browser?.close(); }
  finally { await new Promise(resolve => server.close(resolve)); }
}
