import { spawnSync } from 'node:child_process';
import { copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, renameSync, rmSync } from 'node:fs';
import { basename, join, resolve } from 'node:path';

export function buildReaderWasm(root) {
  return buildWasm(root, true);
}

export function buildFullWasm(root) {
  return buildWasm(root, false);
}

function buildWasm(root, reader) {
  const tools = join(root, 'scripts', 'reader-tools');
  const optimizer = join(tools, 'node_modules', 'binaryen', 'bin', 'wasm-opt');
  if (!existsSync(optimizer)) {
    throw new Error('Install the Reader build tools with npm ci --prefix scripts/reader-tools.');
  }
  const targetRoot = resolve(root, process.env.CARGO_TARGET_DIR || 'target');
  const target = reader ? join(targetRoot, 'ktory-reader') : targetRoot;
  const triple = 'wasm32-unknown-unknown';
  const profile = 'wasm-release';
  const build = spawnSync('cargo', [
    'build', '--manifest-path', join(root, 'Cargo.toml'), '--locked', '-p', 'ktory-wasm',
    '--target', triple, '--profile', profile, '--target-dir', target,
    '-Zbuild-std=std,panic_abort', '-Zbuild-std-features=optimize_for_size', '-Zpanic-immediate-abort',
    '--config', 'profile.wasm-release.panic="immediate-abort"',
    ...(reader ? ['--no-default-features', '--features', 'compact-reader'] : []),
  ], { cwd: tools, stdio: 'inherit' });
  if (build.error) throw build.error;
  if (build.status !== 0) throw new Error(`Reader WASM build failed (${build.status ?? build.signal}).`);

  const artifacts = join(target, triple, profile);
  const optimized = join(artifacts, 'ktory_wasm.optimized.wasm');
  const temp = mkdtempSync(join(artifacts, '.wasm-opt-'));
  try {
    const output = join(temp, 'ktory_wasm.wasm');
    // The stripped Rust binary does not carry its target-features section.
    const optimize = spawnSync(process.execPath, [
      optimizer, join(artifacts, 'ktory_wasm.wasm'), '-Oz', '-o', output,
      // Keep larger one-caller functions separate in the size-limited Reader.
      ...(reader ? ['--converge', '--one-caller-inline-max-function-size=100', '--reorder-functions', '--reorder-locals'] : []),
      '--enable-bulk-memory', '--enable-bulk-memory-opt', '--enable-nontrapping-float-to-int',
      '--enable-sign-ext', '--enable-mutable-globals', '--enable-multivalue', '--enable-reference-types',
    ], { cwd: root, stdio: 'inherit' });
    if (optimize.error) throw optimize.error;
    if (optimize.status !== 0) throw new Error(`Reader wasm-opt failed (${optimize.status ?? optimize.signal}).`);
    renameSync(output, optimized);
  } finally {
    rmSync(temp, { recursive: true, force: true });
  }
  return optimized;
}

export function stageReaderAssets(root, site, wasm, { includeMedia = true, includeTypes = false } = {}) {
  const webroot = join(root, 'src', 'Ktory.Reader', 'wwwroot');
  cpSync(webroot, site, {
    recursive: true,
    filter: source => includeMedia || !['audio', 'portraits'].includes(basename(source)),
  });
  const bindings = includeTypes ? ['ktory-wasm.js', 'ktory-wasm.d.ts', 'index.d.ts'] : ['ktory-wasm.js'];
  for (const file of bindings) {
    copyFileSync(join(root, 'packages', 'ktory-wasm', file), join(site, file));
  }
  const stage = join(site, 'web-stage');
  mkdirSync(stage, { recursive: true });
  for (const file of ['stage-audio.js', 'stage-deliveries.js', 'stage-reducer.js', 'stage-renderer.js',
    'stage-view.js', 'stage.css', 'standard_tags.json']) {
    copyFileSync(join(root, 'packages', 'ktory-web-player', file), join(stage, file));
  }
  copyHighlighting(root, site);
  copyFileSync(wasm, join(site, 'ktory_wasm.wasm'));
}

function copyHighlighting(root, site) {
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
