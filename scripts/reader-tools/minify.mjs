import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { transformSync } from 'esbuild';
import { minify } from 'html-minifier-terser';

export async function minifyReaderAssets(site) {
  for (const [loader, files] of [
    ['js', ['app.js', 'reader-editor.js', 'reader-stage.js', 'standalone-init.js', 'standalone-boot.js', 'ktory-wasm.js', 'editor-highlighting.mjs', 'inline-text.mjs', 'highlighting/renderer.mjs']],
    ['css', ['style.css', 'reader-editor.css', 'highlighting/colors.css']]
  ]) {
    for (const filename of files) {
      const path = join(site, filename);
      const source = readFileSync(path, 'utf8');
      const { code } = transformSync(source, { loader, minify: true, sourcefile: filename });
      writeFileSync(path, code);
    }
  }
  const html = join(site, 'index.html');
  const markup = await minify(readFileSync(html, 'utf8'), {
    collapseWhitespace: true,
    conservativeCollapse: true,
    removeComments: true,
    minifyJS: source => transformSync(source, { loader: 'js', minify: true }).code.trim(),
  });
  writeFileSync(html, markup);
}
