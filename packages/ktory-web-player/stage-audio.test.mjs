import assert from 'node:assert/strict';
import test from 'node:test';
import {stageAudio} from './stage-audio.js';

class Media extends EventTarget {
  src = '';
  volume = 1;
  currentTime = 0;
  readyState = 0;
  paused = true;
  plays = 0;
  canPlayType() { return 'probably'; }
  getAttribute() { return this.src; }
  removeAttribute() { this.src = ''; }
  load() { this.currentTime = 0; }
  pause() { this.paused = true; }
  async play() {
    this.plays++;
    this.paused = false;
    this.dispatchEvent(new Event('playing'));
  }
}

function setup(t) {
  const media = [];
  const parameters = [];
  const diagnostics = [];
  const original = {window: globalThis.window, Audio: globalThis.Audio};
  t.after(() => Object.assign(globalThis, original));
  globalThis.Audio = class extends Media {
    constructor() { super(); media.push(this); }
  };
  globalThis.window = {AudioContext: class {
    state = 'running';
    currentTime = 5;
    async resume() {}
    createGain() {
      const calls = [];
      const gain = {
        value: 1, calls,
        cancelScheduledValues: (...args) => calls.push(['cancel', ...args]),
        setValueAtTime: (...args) => calls.push(['set', ...args]),
        linearRampToValueAtTime: (...args) => calls.push(['ramp', ...args]),
      };
      parameters.push(gain);
      return {gain, connect() {}, disconnect() {}};
    }
    createMediaElementSource() { return {connect() {}, disconnect() {}}; }
  }};
  const audio = stageAudio({candidates: (_, id) => [
    `https://player.test/${id}.ogg`, `https://player.test/${id}.mp3`,
  ]}, (...issue) => diagnostics.push(issue));
  return {audio, media, parameters, diagnostics};
}

const song = {id: 'song', volume: .8, seconds: .3, loop: true, line: 12};

test('queued music starts from zero on audio unlock; resume keeps its media position', async t => {
  const {audio, media, parameters} = setup(t);
  audio.set('bgm', song);
  const [track] = media;
  assert.equal(track.plays, 0);
  await audio.unlock();
  assert.equal(track.plays, 1);
  assert.equal(track.loop, true);
  assert.deepEqual(parameters.at(-1).calls.slice(-3), [['cancel', 5], ['set', 0, 5], ['ramp', .8, 5.3]]);
  await audio.unlock();
  assert.equal(track.plays, 1);

  track.readyState = 1;
  track.currentTime = 12.5;
  audio.set('bgm', {...song, paused: true});
  assert.equal(track.paused, true);
  assert.equal(audio.time('bgm'), 12.5);
  audio.set('bgm', {...song, volume: .3, loop: false});
  assert.equal(track.paused, false);
  assert.equal(track.loop, false);
  assert.equal(audio.time('bgm'), 12.5);
  assert.equal(media.length, 1);
  audio.stopMusic(0);
  assert.equal(audio.time('bgm'), null);
  assert.equal(track.paused, true);
});

test('clock reset waits for metadata and failed media can fall back without reviving retired tracks', async t => {
  const {audio, media, diagnostics} = setup(t);
  await audio.unlock();
  audio.set('bgm', song, 20, true);
  const [track] = media;
  track.currentTime = 4;
  audio.resetClock();
  assert.equal(track.currentTime, 4);
  assert.equal(audio.time('bgm'), null);
  track.readyState = 1;
  track.dispatchEvent(new Event('loadedmetadata'));
  assert.equal(audio.time('bgm'), 4);
  audio.resetClock();
  assert.equal(audio.time('bgm'), 0);
  track.error = {code: 4};
  track.dispatchEvent(new Event('error'));
  assert.match(track.src, /song\.mp3$/);
  assert.equal(audio.time('bgm'), null);
  assert.deepEqual(diagnostics[0].slice(0, 2), ['warning', 'audio.decode']);
  assert.equal(diagnostics[0][3], 12);

  audio.stopMusic(.3);
  audio.stopMusic(0);
  audio.set('bgm', song);
  track.dispatchEvent(new Event('error'));
  assert.equal(track.src, '');
  assert.equal(track.paused, true);
  assert.equal(media[1].currentTime, 0);
  assert.equal(media[1].paused, false);
});
