import { mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { buildReaderWasm, stageReaderAssets } from './reader-assets.mjs';
import { minifyReaderAssets } from './reader-tools/minify.mjs';

const root = fileURLToPath(new URL('../', import.meta.url));
const reader = join(root, 'artifacts', 'reader');
const samplesRoot = join(root, 'samples');
const decoder = new TextDecoder();

function readText(path) {
  return decoder.decode(readFileSync(path));
}

function sampleTitle(source, fallback) {
  const trim = text => text.replace(/^\p{White_Space}+|\p{White_Space}+$/gu, '');
  for (const rawLine of source.split(/\r\n|\n|\r/)) {
    const line = trim(rawLine);
    if (!line) continue;
    if (!line.startsWith('//')) break;

    const marker = line.match(/title:/i);
    if (marker) {
      const title = trim(line.slice(marker.index + marker[0].length));
      if (title) return title;
    }
  }
  return fallback;
}

function buildSampleCatalog() {
  const names = readdirSync(samplesRoot, { withFileTypes: true })
    .filter(entry => entry.isFile() && /\.ktr$/i.test(entry.name))
    .map(entry => entry.name)
    .sort(new Intl.Collator('en-US').compare);
  // The Reader uses the first sample as its initial story.
  const opening = names.indexOf('sample.ktr');
  if (opening > 0) names.unshift(...names.splice(opening, 1));
  const samples = new Map();
  for (const name of names) {
    const source = readText(join(samplesRoot, name));
    samples.set(sampleTitle(source, name.slice(0, -4)), source);
  }
  // Keep the first insertion position of duplicate titles, including numeric titles.
  const entries = Array.from(samples, ([title, source]) => `${JSON.stringify(title)}:${JSON.stringify(source)}`);
  const declarations = JSON.stringify(readText(join(root, 'docs', 'ktory.stage.v1.tags.json')));
  return `{"samples":{${entries.join(',')}},"declarations":${declarations}}\n`;
}

const wasm = buildReaderWasm(root);

mkdirSync(reader, { recursive: true });
const site = mkdtempSync(join(reader, '.build-'));
try {
  stageReaderAssets(root, site, wasm);
  await minifyReaderAssets(site);
  writeFileSync(join(site, 'samples.json'), buildSampleCatalog());

  const output = join(reader, 'wwwroot');
  rmSync(output, { recursive: true, force: true });
  renameSync(site, output);
  console.log(`Built the static Reader: ${output}`);
} finally {
  rmSync(site, { recursive: true, force: true });
}
