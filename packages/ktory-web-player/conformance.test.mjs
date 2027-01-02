import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {initialStage, reduceStage, stageTags} from './stage-reducer.js';

const read = path => JSON.parse(readFileSync(new URL(path, import.meta.url), 'utf8'));
const fixtures = read('../../crates/ktory-conformance/stage/stage-v1.json');
const schema = read('./standard_tags.json');
assert.equal(fixtures.schemaVersion, 1);
const colors = {white: '#FFFFFF', black: '#000000', red: '#D93838'};

function check(actual, expected, path = 'stage') {
  if (Array.isArray(expected)) {
    assert.equal(actual.length, expected.length, path);
    expected.forEach((item, index) => check(actual[index], item, `${path}[${index}]`));
  } else if (expected !== null && typeof expected === 'object') {
    assert.ok(actual && typeof actual === 'object', path);
    for (const [key, value] of Object.entries(expected)) check(actual[key], value, `${path}.${key}`);
  } else {
    assert.equal(actual ?? null, expected, path);
  }
}

for (const scenario of fixtures.cases) {
  test(scenario.name, () => {
    const stage = initialStage();
    const warnings = [];
    const report = (_severity, _code, _message, line) => warnings.push(line);
    const normalize = stageTags(schema, report);
    for (const beat of scenario.beats) {
      warnings.length = 0;
      const effects = beat.tags.map(tag => normalize(tag, beat.line)).filter(Boolean);
      const result = reduceStage(stage, effects, {
        dialogue: beat.kind === 'line', directive: beat.kind === 'directive',
        choice: beat.kind === 'choice', speaker: Boolean(beat.speaker), speakerId: beat.speakerId, report,
      });
      const shots = result.shots.map(shot => shot.color ?
        {...shot, color: colors[shot.color] ?? shot.color.toUpperCase()} : shot);
      check({...stage, warnings, shots, hold: result.hold, animations: result.animations}, beat.expect, `line ${beat.line}`);
      assert.deepEqual(warnings, beat.expect.warnings ?? []);
    }
  });
}
