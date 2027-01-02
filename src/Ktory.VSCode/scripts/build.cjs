const fs = require('node:fs');
const path = require('node:path');
const { execFileSync } = require('node:child_process');
const vsce = require('@vscode/vsce');
const { sourceRoot, repoRoot, extensionRoot, buildRoot } = require('./paths.cjs');

async function build({ version } = {}) {
  for (const file of ['extension.js', 'webview.js', 'linter.js']) {
    execFileSync(process.execPath, ['--check', path.join(sourceRoot, file)], { stdio: 'inherit' });
  }
  const stagedExtension = path.join(buildRoot, 'extension');
  const reader = path.join(stagedExtension, 'reader');
  fs.rmSync(buildRoot, { recursive: true, force: true });
  try {
    const { buildFullWasm, stageReaderAssets } = await import('../../../scripts/reader-assets.mjs');
    const wasm = buildFullWasm(repoRoot);

    // The source .vscodeignore is the single file allowlist for the staged extension.
    const files = await vsce.listFiles({ cwd: sourceRoot, packageManager: vsce.PackageManager.None });
    for (const file of files) {
      if (file.startsWith('reader/')) continue; // Never reuse a legacy generated Reader.
      const target = path.join(stagedExtension, file);
      fs.mkdirSync(path.dirname(target), { recursive: true });
      fs.copyFileSync(path.join(sourceRoot, file), target);
    }
    fs.writeFileSync(path.join(stagedExtension, '.vscodeignore'),
      fs.readFileSync(path.join(sourceRoot, '.vscodeignore'), 'utf8') + '\n!reader/**\n');
    const manifestPath = path.join(stagedExtension, 'package.json');
    const manifest = JSON.parse(fs.readFileSync(manifestPath, 'utf8'));
    if (version) manifest.version = version;
    // Build tooling stays in src; the staged directory is a self-contained runtime.
    delete manifest.scripts;
    delete manifest.devDependencies;
    fs.writeFileSync(manifestPath, JSON.stringify(manifest, null, 2) + '\n');
    stageReaderAssets(repoRoot, reader, wasm, { includeMedia: false, includeTypes: true });
    fs.copyFileSync(path.join(repoRoot, 'docs', 'ktory.stage.v1.animations.json'),
      path.join(reader, 'web-stage', 'animations.json'));
    // The extension host imports the Reader's browser loader as an ES module.
    fs.writeFileSync(path.join(reader, 'package.json'), '{"type":"module"}\n');

    const git = (...args) => execFileSync('git', args, { cwd: repoRoot, encoding: 'utf8' }).trim();
    fs.writeFileSync(path.join(reader, 'build-info.json'), JSON.stringify({
      sourceCommit: git('rev-parse', 'HEAD'),
      dirty: Boolean(git('status', '--porcelain')),
      builtAt: process.env.SOURCE_DATE_EPOCH
        ? new Date(Number(process.env.SOURCE_DATE_EPOCH) * 1000).toISOString()
        : new Date().toISOString()
    }, null, 2) + '\n');

    fs.rmSync(extensionRoot, { recursive: true, force: true });
    fs.renameSync(stagedExtension, extensionRoot);
    console.log(`Built the offline extension: ${extensionRoot}`);
  } finally {
    fs.rmSync(buildRoot, { recursive: true, force: true });
  }
}

module.exports = { build };
if (require.main === module) build().catch(error => { console.error(error); process.exitCode = 1; });
