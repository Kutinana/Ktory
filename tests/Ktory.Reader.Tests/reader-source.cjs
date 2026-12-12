const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const inlineText = require('../../src/Ktory.Reader/wwwroot/inline-text.mjs');

const webroot = path.resolve(__dirname, '../../src/Ktory.Reader/wwwroot');
const source = ['reader-editor.js', 'app.js'].map(file => fs.readFileSync(path.join(webroot, file), 'utf8')).join('\n');

function loadReaderSource(context) {
  context.readerInlineText = inlineText;
  vm.runInContext(source + '\ninlineText = readerInlineText;', context);
}

module.exports = { loadReaderSource };
