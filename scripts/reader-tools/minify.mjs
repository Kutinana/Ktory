import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { transformSync } from 'esbuild';
import { minify } from 'html-minifier-terser';

export async function minifyReaderAssets(site) {
  const stage = join(site, 'web-stage');
  const scripts = readdirSync(stage).filter(name => name.endsWith('.js')).map(name => `web-stage/${name}`);
  for (const [loader, files] of [
    ['js', ['app.js', 'reader-editor.js', 'reader-stage.js', 'standalone-init.js', 'standalone-boot.js', 'ktory-wasm.js',
      'editor-highlighting.mjs', 'inline-text.mjs', 'highlighting/renderer.mjs', ...scripts]],
    ['css', ['style.css', 'reader-editor.css', 'highlighting/colors.css', 'web-stage/stage.css']]
  ]) {
    for (const filename of files) {
      const path = join(site, filename);
      const source = readFileSync(path, 'utf8');
      const { code } = transformSync(source, { loader, minify: true, sourcefile: filename });
      writeFileSync(path, code);
    }
  }
  const tags = join(stage, 'standard_tags.json');
  writeFileSync(tags, JSON.stringify(JSON.parse(readFileSync(tags, 'utf8'))));
  const html = join(site, 'index.html');
  const markup = await minify(readFileSync(html, 'utf8'), {
    collapseWhitespace: true,
    conservativeCollapse: true,
    removeComments: true,
    minifyJS: source => transformSync(source, { loader: 'js', minify: true }).code.trim(),
  });
  writeFileSync(html, markup);
}
