import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { copyFile, cp, mkdir, mkdtemp, readFile, rm } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright-core';

const tarball = resolve(process.argv[2]);
const tests = fileURLToPath(new URL('.', import.meta.url));
const consumer = await mkdtemp(join(tmpdir(), 'ktory-consumer-'));
const pkg = join(consumer, 'node_modules/ktory-wasm');
const run = (command, args) => execFileSync(command, args, { cwd: consumer, stdio: 'inherit' });

async function verifyBrowser() {
  const assets = new Map([
    ['/examples/browser.html', 'text/html'], ['/index.js', 'text/javascript'],
    ['/ktory-wasm.js', 'text/javascript'], ['/ktory_wasm.wasm', 'application/wasm'],
  ]);
  const server = createServer(async (request, response) => {
    const type = assets.get(request.url);
    if (!type) return response.writeHead(404).end();
    try {
      response.writeHead(200, { 'Content-Type': type });
      response.end(await readFile(join(pkg, request.url)));
    } catch (error) {
      response.destroy(error);
    }
  });
  await new Promise((ready, reject) => server.once('error', reject).listen(0, '127.0.0.1', ready));
  let browser;
  try {
    browser = await chromium.launch({ channel: 'chrome' });
    const page = await browser.newPage();
    const errors = [];
    page.on('pageerror', error => errors.push(error.message));
    const base = `http://127.0.0.1:${server.address().port}`;
    await page.goto(base + '/examples/browser.html');
    await page.getByText('The lighthouse is quiet.', { exact: true }).waitFor();
    const next = page.getByRole('button', { name: 'Continue' });
    await next.click();
    assert.equal(await page.locator('#line').textContent(), 'A light appears.');
    await next.click();
    assert.equal(await page.locator('#line').textContent(), 'The end.');
    assert.equal(await next.isDisabled(), true);
    const facts = await page.evaluate(async () => {
      const { createKtoryWasm, KtoryError } = await import('ktory-wasm');
      const runtime = await createKtoryWasm('/ktory_wasm.wasm');
      let loadError;
      try { await createKtoryWasm('/missing.wasm'); }
      catch (error) { if (error instanceof KtoryError) loadError = error.code; }
      return [runtime.lint('-> missing')[0].line, loadError];
    });
    assert.deepEqual(facts, [1, 'WASM_LOAD']);
    assert.deepEqual(errors, []);
    console.log(`Browser example and diagnostics passed in Chrome ${browser.version()}.`);
  } finally {
    try { await browser?.close(); }
    finally { await new Promise(resolve => server.close(resolve)); }
  }
}

try {
  run('npm', ['install', '--offline', '--ignore-scripts', '--no-audit', '--no-fund', tarball]);
  const nodeOutput = execFileSync(process.execPath, [join(pkg, 'examples/node.mjs')], { encoding: 'utf8' });
  assert.deepEqual(nodeOutput.trim().split(/\r?\n/), ['The lighthouse is quiet.', 'A light appears.']);
  for (const name of ['consumer.mjs', 'presentation.mjs', 'types.mts']) {
    await copyFile(join(tests, name), join(consumer, name));
  }
  await cp(join(tests, '../conformance/cases/presentation'), join(consumer, 'presentation'), { recursive: true });
  run(process.execPath, ['--test', 'consumer.mjs', 'presentation.mjs']);

  const tsc = join(tests, 'node_modules/typescript/bin/tsc');
  const common = [tsc, '--noEmit', '--strict', '--target', 'ES2022', 'types.mts'];
  run(process.execPath, [...common, '--module', 'nodenext', '--lib', 'ES2022', '--types', 'node',
    '--typeRoots', join(tests, 'node_modules/@types')]);
  await mkdir(join(consumer, 'empty-types'));
  run(process.execPath, [...common, '--module', 'esnext', '--moduleResolution', 'bundler',
    '--lib', 'ES2022,DOM', '--typeRoots', 'empty-types']);
  await verifyBrowser();
} finally {
  await rm(consumer, { recursive: true, force: true });
}
