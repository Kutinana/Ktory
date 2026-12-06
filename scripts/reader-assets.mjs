import { spawnSync } from 'node:child_process';
import { copyFileSync, cpSync, mkdirSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';

export function buildReaderWasm(root) {
  const target = resolve(root, process.env.CARGO_TARGET_DIR || 'target');
  const build = spawnSync('cargo', [
    'build', '--locked', '-p', 'ktory-wasm', '--target', 'wasm32-unknown-unknown', '--release', '--target-dir', target,
  ], { cwd: root, stdio: 'inherit' });
  if (build.error) throw build.error;
  if (build.status !== 0) throw new Error(`Reader WASM build failed (${build.status ?? build.signal}).`);

  return join(target, 'wasm32-unknown-unknown', 'release', 'ktory_wasm.wasm');
}

export function stageReaderAssets(root, site, wasm, { includeMedia = true } = {}) {
  const webroot = join(root, 'src', 'Ktory.WebReader', 'wwwroot');
  cpSync(webroot, site, {
    recursive: true,
    filter: source => includeMedia || !['audio', 'portraits'].includes(basename(source)),
  });
  for (const file of ['ktory-wasm.js', 'ktory-wasm.d.ts', 'index.d.ts']) {
    copyFileSync(join(root, 'packages', 'ktory-wasm', file), join(site, file));
  }
  copyHighlighting(root, site);
  copyFileSync(wasm, join(site, 'ktory_wasm.wasm'));
}

function copyHighlighting(root, site) {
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
