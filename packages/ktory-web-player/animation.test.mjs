import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import test from 'node:test';
import {animationPreset, initialStage, reduceStage, stageTags} from './stage-reducer.js';

const read = file => JSON.parse(readFileSync(new URL(file, import.meta.url), 'utf8'));
const tags = read('./standard_tags.json');
const presets = read('../../docs/ktory.stage.v1.animations.json');
const tag = (name, namedArgs = {}, ...positionalArgs) => ({name, namedArgs, positionalArgs});
const enter = (speaker, image, side, args) => ({
  ...tag('portraitEnter', args, speaker),
  speakerPortrait: tag('portrait', {x: 3, flip: true}, image, side),
});
function play(resolvePreset) {
  const stage = initialStage();
  const warnings = [];
  const report = (_, code, message, line) => warnings.push({code, message, line});
  const normalize = stageTags(tags, report, resolvePreset);
  function apply(context, list) {
    return reduceStage(stage, list.map(t => normalize(t, 10)).filter(Boolean), {...context, report});
  }
  return {
    stage, warnings,
    beat: (...tags) => apply({directive: true}, tags),
    line: (speakerId, ...tags) => apply({dialogue: true, speakerId}, tags),
  };
}

test('project aliases use their own arguments and share standard animation validation and endpoints', () => {
  const {stage, warnings, beat} = play((preset, {entering}) => {
    if (preset.name === 'Memory') return tag('scale', {to: entering ? preset.namedArgs.factor : .8});
  });
  const animation = tag('Memory', {factor: 1.4});
  const result = beat(enter('A', 'day', 'left', {animation}), tag('showUi', {animation}));
  assert.deepEqual(result.animations.map(fx => fx.name), ['scale', 'scale']);
  assert.equal(stage.portraits.left.scale, 140);
  assert.equal(stage.uiScale, 1.4);
  assert.equal(beat(tag('portraitExit', {animation: 'Memory'})).animations[0].to, .8);
  assert.deepEqual(warnings, []);
  beat(tag('showUi', {animation: tag('Memory', {factor: 0})}));
  assert.equal(warnings.length, 1);
  assert.equal(stage.uiScale, 1.4);
});

test('entry uses the bound speaker portrait once and keeps the overridden image and position through narration', () => {
  const {stage, warnings, beat, line} = play();
  const alice = enter('Alice', 'day', 'left', {id: 'night', side: 'right', animation: tag('ScaLe', {To: 1.2})});
  const bob = enter('Bob', 'shadow', 'center', {animation: 'instant'});
  const result = beat(alice, bob);
  assert.equal(result.hold, 0);
  assert.deepEqual(result.animations.map(a => [a.target, a.name, a.seconds]), [['right', 'scale', .3], ['center', 'instant', 0]]);
  assert.equal(stage.portraits.right.scale, 120);
  assert.equal(stage.portraits.right.flip, true);
  assert.equal(stage.portraits.right.x, 3);
  assert.equal(stage.portraits.right.id, 'night');
  assert.equal(stage.portraits.right.speaker, 'Alice');
  assert.deepEqual(line('Alice', alice.speakerPortrait, tag('expression', {id: 'sad'})).animations, []);
  assert.equal(stage.activeSpeaker, 'Alice');
  assert.equal(stage.portraits.right.expression, 'sad');
  assert.equal(stage.portraits.left, undefined);
  const saved = JSON.parse(JSON.stringify(stage));
  assert.equal(saved.animations, undefined);
  assert.equal(saved.portraits.right.scale, 120);
  line(null);
  assert.equal(stage.activeSpeaker, '');
  assert.equal(stage.portraits.right.expression, 'sad');
  line('Bob', bob.speakerPortrait, tag('portrait', {id: 'other', side: 'right'}));
  assert.equal(stage.activeSpeaker, 'Bob');
  assert.equal(stage.portraits.right.id, 'night');
  const exit = beat(tag('portraitExit', {animation: tag('slide', {to: 'left'})}, 'Bob'));
  assert.equal(exit.animations[0].direction, 'left');
  assert.equal(stage.activeSpeaker, '');
  assert.equal(stage.portraits.center, undefined);
  line('Bob', bob.speakerPortrait);
  assert.equal(stage.activeSpeaker, 'Bob');
  beat(tag('portraitExit'));
  assert.equal(stage.portraits.right, undefined);
  assert.equal(stage.portraits.center.id, 'shadow');
  line(null);
  assert.deepEqual(stage.portraits, {});
  assert.deepEqual(warnings, []);
});

test('only the final animation on a slot survives and UI uses the same presets', () => {
  const {stage, beat} = play();
  const actions = beat(enter('A', 'a', 'left'), enter('A', 'a', 'right'), enter('B', 'b', 'right'),
    tag('hideUi', {animation: 'instant'}), tag('showUi', {animation: tag('fade', {from: 0, to: .6, seconds: 0})}));
  assert.deepEqual(actions.animations.map(a => a.target), ['right', 'ui']);
  assert.equal(stage.portraits.left, undefined);
  assert.equal(stage.portraits.right.speaker, 'B');
  assert.equal(stage.uiOpacity, .6);
  assert.equal(stage.uiSeconds, 0);
  assert.equal(beat(enter('C', 'c', 'center'), tag('portraitClear')).animations.length, 0);
  assert.deepEqual(stage.portraits, {});
  beat(tag('hideUi', {animation: 'scale'}));
  assert.equal(stage.hidden, true);
  beat(tag('showUi', {animation: tag('scale', {to: 1.5})}));
  assert.equal(stage.uiScale, 1.5);
  assert.equal(stage.uiOpacity, 1);
  beat(tag('showUi', {seconds: .5}));
  assert.equal(stage.uiScale, 1);
  assert.equal(stage.uiSeconds, .5);
});

test('standard preset names, types, directions, ranges and phases agree with the schema', () => {
  for (const [name, {params}] of Object.entries(presets)) {
    for (const entering of [false, true]) {
      assert.equal(animationPreset(name, entering).name, name);
      assert.equal(animationPreset(tag(name), entering).name, name);
      for (const param of params) {
        const matches = !param.phase || param.phase === (entering ? 'enter' : 'exit');
        const normalized = arg => animationPreset(tag(name, {[param.name]: arg}), entering);
        assert.equal(normalized(false), null, name + '.' + param.name);
        for (const sample of param.enum ?? [param.min ?? 1, param.max ?? 1]) {
          assert.equal(Boolean(normalized(sample)), matches, name + '.' + param.name);
        }
        if (param.min !== undefined) assert.equal(normalized(param.min - .1), null);
        if (param.exclusiveMin !== undefined) assert.equal(normalized(param.exclusiveMin), null);
        if (param.max !== undefined) assert.equal(normalized(param.max + .1), null);
      }
    }
  }
});

test('invalid directions, duplicate durations and wrong beats warn without changing on-stage actors', () => {
  const {stage, warnings, beat, line} = play();
  beat(tag('portraitEnter', {id: 'Alice'}, 'a'));
  const saved = JSON.parse(JSON.stringify(stage.portraits));
  for (const bad of [
    tag('portraitEnter', {}, 'missing'), tag('portraitEnter', {id: 'none'}, 'a'),
    tag('portraitExit', {animation: tag('fade', {from: 'left'})}),
    tag('portraitExit', {animation: tag('instant', {seconds: 1})}),
    tag('portraitExit', {animation: tag('jump', {from: 'left'})}),
    tag('portraitExit', {animation: tag('slide', {}, 'left')}),
    tag('hideUi', {seconds: 0, animation: 'instant'}),
    tag('hideUi', {animation: 1}),
  ]) {
    const count = warnings.length;
    assert.deepEqual(beat(bad).animations, []);
    assert.equal(warnings.length, count + 1);
    assert.equal(warnings.at(-1).line, 10);
  }
  line('a', tag('portraitExit'));
  assert.match(warnings.at(-1).message, /directive/);
  assert.deepEqual(stage.portraits, saved);
  assert.equal(stage.hidden, false);
  const custom = tag('MyEntrance', {angle: 37});
  const [motion] = beat(tag('portraitExit', {animation: custom})).animations;
  assert.equal(warnings.at(-1).code, 'stage.unknown-animation');
  assert.deepEqual(motion.custom, custom);
  assert.equal(motion.name, 'fade');
});
