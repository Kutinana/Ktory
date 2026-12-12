const test = require('node:test');
const assert = require('node:assert/strict');
const { reader } = require('./reader-env.cjs');

test('dialogue renders the speaker without a custom emotion badge', () => {
  const r = reader();
  r.updateState({ status: 'SuspendedAtBeat', sessionId: 'portrait', presentationId: 1, requestedLanguage: 'en',
    payload: { stepType: 'Text', speaker: 'Alice', content: 'hello', tags: [
      { name: 'emotion', positionalArgs: ['smile'] }
    ] } });
  const passage = r.el.storyStream.children.at(-1);
  assert.match(passage.innerHTML, /speaker-name">Alice/);
  assert.doesNotMatch(passage.innerHTML, /speaker-emotion-tag|smile/);
});
