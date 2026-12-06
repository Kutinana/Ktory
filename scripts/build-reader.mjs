import { spawnSync } from 'node:child_process';
import { copyFileSync, cpSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../', import.meta.url));
const target = resolve(root, process.env.CARGO_TARGET_DIR || 'target');
const reader = join(root, 'artifacts', 'reader');
const webroot = join(root, 'src', 'Ktory.WebReader', 'wwwroot');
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
  // Match the resource names used by EmbeddedSamples in the C# host.
  const names = readdirSync(samplesRoot, { withFileTypes: true })
    .filter(entry => entry.isFile() && /\.ktr$/i.test(entry.name))
    .map(entry => entry.name)
    .sort(new Intl.Collator('en-US').compare);
  const samples = new Map();
  for (const name of names) {
    const source = readText(join(samplesRoot, name));
    samples.set(sampleTitle(source, `Ktory.Wasm.${name.slice(0, -4)}`), source);
  }
  // Keep the first insertion position of duplicate titles, including numeric titles.
  const entries = Array.from(samples, ([title, source]) => `${JSON.stringify(title)}:${JSON.stringify(source)}`);
  const declarations = JSON.stringify(readText(join(samplesRoot, 'ktory.tags.json')));
  return `{"samples":{${entries.join(',')}},"declarations":${declarations}}\n`;
}

function copyHighlighting(site) {
  // Mirror the paths in Directory.Build.targets for the static build.
  const highlighting = join(site, 'highlighting');
  mkdirSync(highlighting, { recursive: true });
  const assets = {
    'ktory.tmLanguage.json': 'src/Ktory.VSCode/syntaxes/ktory.tmLanguage.json',
    'renderer.mjs': 'src/Ktory.Highlighting/renderer.mjs',
    'theme.mjs': 'src/Ktory.Highlighting/theme.mjs',
    'colors.css': 'src/Ktory.Highlighting/colors.css',
    'textmate.js': 'src/Ktory.VSCode/node_modules/vscode-textmate/release/main.js',
    'oniguruma.js': 'src/Ktory.VSCode/node_modules/vscode-oniguruma/release/main.js',
    'onig.wasm': 'src/Ktory.VSCode/node_modules/vscode-oniguruma/release/onig.wasm',
    'textmate-LICENSE.md': 'src/Ktory.VSCode/node_modules/vscode-textmate/LICENSE.md',
    'oniguruma-LICENSE.txt': 'src/Ktory.VSCode/node_modules/vscode-oniguruma/LICENSE.txt',
    'oniguruma-NOTICES.txt': 'src/Ktory.VSCode/node_modules/vscode-oniguruma/NOTICES.txt',
  };
  for (const [name, source] of Object.entries(assets)) {
    copyFileSync(join(root, source), join(highlighting, name));
  }
}

const build = spawnSync('cargo', [
  'build', '--locked', '-p', 'ktory-wasm', '--target', 'wasm32-unknown-unknown', '--release', '--target-dir', target,
], { cwd: root, stdio: 'inherit' });
if (build.error) throw build.error;
if (build.status !== 0) process.exit(build.status || 1);

mkdirSync(reader, { recursive: true });
const site = mkdtempSync(join(reader, '.build-'));
try {
  cpSync(webroot, site, { recursive: true });
  copyHighlighting(site);
  copyFileSync(join(target, 'wasm32-unknown-unknown', 'release', 'ktory_wasm.wasm'), join(site, 'ktory_wasm.wasm'));
  writeFileSync(join(site, 'samples.json'), buildSampleCatalog());

  const output = join(reader, 'wwwroot');
  rmSync(output, { recursive: true, force: true });
  renameSync(site, output);
  console.log(`Built the static Reader: ${output}`);
} finally {
  rmSync(site, { recursive: true, force: true });
}
