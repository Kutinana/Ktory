const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const inlineText = require('../../src/Ktory.Reader/wwwroot/inline-text.mjs');

const source = fs.readFileSync(path.resolve(__dirname, '../../src/Ktory.Reader/wwwroot/app.js'), 'utf8');

function loadReaderSource(context) {
  context.readerInlineText = inlineText;
  vm.runInContext(source + '\ninlineText = readerInlineText;', context);
}

module.exports = { loadReaderSource };
