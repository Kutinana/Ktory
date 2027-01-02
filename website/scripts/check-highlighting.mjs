import assert from 'node:assert/strict';
import fs from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { roles } from '../../src/Ktory.Highlighting/theme.mjs';

const dist = fileURLToPath(new URL('../dist/', import.meta.url));
let pages = 0;
async function checkAssets(directory) {
  for (const entry of await fs.readdir(directory, { withFileTypes: true })) {
    const file = path.join(directory, entry.name);
    if (entry.isDirectory()) await checkAssets(file);
    else if (entry.name.endsWith('.html')) {
      const html = await fs.readFile(file, 'utf8');
      for (const [, asset] of html.matchAll(/(?:href|src)="(\/_astro\/ec\.[^"]+)"/g)) {
        await assert.doesNotReject(fs.access(path.join(dist, asset.slice(1))), `Missing code-block asset ${asset} in ${file}`);
      }
      pages++;
    }
  }
}
await checkAssets(dist);

// A cached page can still reference existing assets while retaining an old grammar
// or theme. Verify real rendered tokens against the shared dark palette as well.
const tokensIn = html => [...html.matchAll(/<span style="([^"]+)">([^<]+)<\/span>/g)];
const darkColorFor = roleName => roles.find(role => role.name === roleName).dark.toUpperCase();
for (const locale of ['', 'en/', 'ja/']) {
  const file = path.join(dist, locale, '02-syntax/05-speaker-defaults/index.html');
  const html = await fs.readFile(file, 'utf8');
  const tokens = tokensIn(html);
  for (const [text, roleName] of [['@speaker', 'declaration'], ['alice', 'speaker'], ['zh', 'locale'], ['.portrait', 'decorator']]) {
    const color = darkColorFor(roleName);
    assert.ok(tokens.some(([, style, value]) => value === text && style.toUpperCase().includes(color)), `Stale or missing ${roleName} highlighting in ${file}`);
  }
  const decoratorPage = await fs.readFile(path.join(dist, locale, '02-syntax/01-anchor-decorator/index.html'), 'utf8');
  const decoratorTokens = tokensIn(decoratorPage);
  const stringColor = darkColorFor('string');
  assert.ok(decoratorTokens.some(([, style, value]) => value === '.wait' && style.toUpperCase().includes(stringColor)),
    `Missing literal .wait highlighting in ${locale || 'zh'} documentation`);
  const decoratorColor = darkColorFor('decorator');
  for (const value of ['point', 'scale']) {
    assert.ok(decoratorTokens.some(([, style, text]) => text === value && style.toUpperCase().includes(decoratorColor)),
      `Missing parameterized value ${value} in ${locale || 'zh'} documentation`);
  }
  for (const text of ['&lt;.wait(0.3)', '&lt;.ruby(', '&lt;/.ruby', '&lt;/.b']) {
    assert.ok(decoratorTokens.some(([, style, value]) => value.includes(text) && style.toUpperCase().includes(decoratorColor)),
      `Missing inline modifier highlighting for ${text} in ${locale || 'zh'} documentation`);
  }
  const flowPage = await fs.readFile(path.join(dist, locale, '02-syntax/03-control-flow/index.html'), 'utf8');
  const flowTokens = tokensIn(flowPage);
  const keywordColor = darkColorFor('keyword');
  for (const text of ['=== 塔顶 ===', '=== 归途 ===', '塔顶', '归途', '#if', '#elif', '#else']) {
    assert.ok(flowTokens.some(([, style, value]) => value === text && style.toUpperCase().includes(keywordColor)),
      `Missing highlighting for "${text}" in ${locale || 'zh'} control-flow documentation`);
  }
}
console.log(`Highlighting verified: code assets in ${pages} pages and current token colors in all three documentation languages.`);
