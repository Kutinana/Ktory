import assert from 'node:assert/strict';
import test from 'node:test';

import {stageAudio} from './stage-audio.js';
import {initialStage, reduceStage} from './stage-reducer.js';

test('hideUi persists through dialogue and narration until a choice or showUi', () => {
  const stage = initialStage();
  reduceStage(stage, [{name: 'hideui', seconds: 2}], {directive: true});
  reduceStage(stage, [], {dialogue: true, speaker: true});
  assert.equal(stage.hidden, true);
  reduceStage(stage, [], {dialogue: true});
  assert.equal(stage.hidden, true);
  reduceStage(stage, [], {choice: true});
  assert.equal(stage.hidden, false);
  assert.equal(stage.uiSeconds, .25);

  reduceStage(stage, [{name: 'hideui', seconds: 2}], {directive: true});
  reduceStage(stage, [{name: 'showui', seconds: 1}], {dialogue: true});
  assert.equal(stage.hidden, false);
  assert.equal(stage.uiSeconds, 1);
});

test('portraitClear preserves other slots and the exit duration, including zero', () => {
  const stage = initialStage();
  reduceStage(stage, [
    {name: 'portrait', id: 'one', side: 'left'},
    {name: 'portrait', id: 'two', side: 'right'},
  ], {directive: true});
  reduceStage(stage, [{name: 'portraitclear', side: 'left', seconds: 0}], {directive: true});
  assert.equal(stage.portraits.left, undefined);
  assert.equal(stage.portraits.right.id, 'two');
  assert.equal(stage.portraitExit.left, 0);

  reduceStage(stage, [{name: 'portraitclear', side: 'all', seconds: 2}], {directive: true});
  assert.deepEqual(stage.portraits, {});
  assert.equal(stage.portraitExit.right, 2);
  reduceStage(stage, [], {dialogue: true});
  assert.deepEqual(stage.portraitExit, {});
});

test('audio fade starts at zero on playing and clock reset can precede metadata', async t => {
  const mediaElements = [];
  const parameters = [];
  class Media extends EventTarget {
    readyState = 0;
    duration = 60;
    paused = true;
    seeks = [];

    constructor() {
      super();
      mediaElements.push(this);
    }
    canPlayType() { return 'probably'; }
    getAttribute() { return this.src; }
    async play() { this.paused = false; }
    set currentTime(value) {
      if (!this.readyState) throw new Error('Cannot seek before metadata');
      this.seeks.push(value);
    }
    get currentTime() { return this.seeks.at(-1) ?? 0; }
  }
  class Context {
    state = 'running';
    currentTime = 1;
    destination = {};
    async resume() {}
    createMediaElementSource() { return {connect() {}}; }
    createGain() {
      const events = [];
      const gain = {
        value: 1,
        cancelScheduledValues(time) { events.push(['cancel', time]); },
        setValueAtTime(value, time) { events.push(['set', value, time]); },
        linearRampToValueAtTime(value, time) { events.push(['ramp', value, time]); },
      };
      parameters.push(events);
      return {gain, connect() {}};
    }
  }
  const originals = {Audio: globalThis.Audio, window: globalThis.window};
  Object.assign(globalThis, {Audio: Media, window: {AudioContext: Context}});
  t.after(() => Object.assign(globalThis, originals));

  const audio = stageAudio({candidates: () => ['https://example.test/music.ogg']}, () => {});
  await audio.unlock();
  audio.set('bgm', {id: 'music', seconds: 2, volume: .8}, 35);
  const [media] = mediaElements;
  const events = parameters.at(-1);
  assert.deepEqual(events, [['cancel', 1], ['set', 0, 1]]);

  audio.resetClock();
  media.readyState = 1;
  media.dispatchEvent(new Event('loadedmetadata'));
  assert.deepEqual(media.seeks, []);
  media.dispatchEvent(new Event('playing'));
  assert.deepEqual(events.slice(-3), [['cancel', 1], ['set', 0, 1], ['ramp', .8, 3]]);
  audio.resetClock();
  assert.deepEqual(media.seeks, [0]);
});
