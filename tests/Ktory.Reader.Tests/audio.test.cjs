const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');

function makeElement(tag = 'div') {
  const listeners = {};
  const classes = new Set();
  const children = [];
  const el = {
    tagName: tag.toUpperCase(),
    innerHTML: '',
    textContent: '',
    style: {},
    dataset: {},
    classList: {
      add: (...names) => names.forEach(n => classes.add(n)),
      remove: (...names) => names.forEach(n => classes.delete(n)),
      contains: name => classes.has(name),
      toggle: (name, force) => {
        if (force === undefined) {
          if (classes.has(name)) { classes.delete(name); return false; }
          classes.add(name); return true;
        }
        if (force) classes.add(name); else classes.delete(name);
        return force;
      }
    },
    addEventListener: (event, fn) => {
      listeners[event] = listeners[event] || [];
      listeners[event].push(fn);
    },
    removeEventListener: (event, fn) => {
      if (!listeners[event]) return;
      listeners[event] = listeners[event].filter(f => f !== fn);
    },
    dispatchEvent: event => {
      for (const fn of listeners[event.type] || []) fn(event);
    },
    appendChild: child => { children.push(child); return child; },
    remove() {},
    querySelector: () => makeElement('div'),
    querySelectorAll: () => [],
    offsetWidth: 100
  };
  return el;
}

class MockAudio {
  static instances = [];

  constructor() {
    this.src = '';
    this.loop = false;
    this.volume = 1.0;
    this.paused = true;
    this.currentTime = 0;
    this.readyState = 1;
    this.played = false;
    this.playCalls = 0;
    MockAudio.instances.push(this);
  }

  play() {
    this.playCalls++;
    this.paused = false;
    this.played = true;
    return Promise.resolve();
  }

  pause() {
    this.paused = true;
  }
}

function loadReaderEnv(hostMode = false) {
  MockAudio.instances = [];
  const elements = {};
  const timers = new Map();
  let nextId = 0;
  const element = id => elements[id] || (elements[id] = makeElement('div'));

  let mockTime = 1000;
  const rafCallbacks = new Map();

  const warnings = [];
  const context = vm.createContext({
    console: { ...console, warn: message => warnings.push(message) },
    Audio: MockAudio,
    performance: {
      now: () => mockTime
    },
    Event: class { constructor(type) { this.type = type; } },
    document: {
      body: element('body'),
      getElementById: element,
      createElement: tag => makeElement(tag),
      addEventListener() {},
      dispatchEvent() {}
    },
    window: hostMode ? { ktoryReaderHost: {} } : {},
    setTimeout: (fn, delay) => {
      const id = ++nextId;
      timers.set(id, { fn, delay });
      return id;
    },
    clearTimeout: id => timers.delete(id),
    setInterval: () => ++nextId,
    clearInterval: () => {},
    requestAnimationFrame: fn => {
      const id = ++nextId;
      rafCallbacks.set(id, fn);
      return id;
    },
    cancelAnimationFrame: id => {
      rafCallbacks.delete(id);
    }
  });

  const flushRaf = (advanceMs = 600) => {
    mockTime += advanceMs;
    const cbs = Array.from(rafCallbacks.values());
    rafCallbacks.clear();
    for (const cb of cbs) {
      cb(mockTime);
    }
  };

  vm.runInContext(fs.readFileSync(path.resolve(__dirname, '../../src/Ktory.WebReader/wwwroot/app.js'), 'utf8'), context);
  vm.runInContext(`
    globalThis.api = {
      state, el,
      resolveAudioUrl,
      playBgm, setBgmVolume, stopBgm, processAudioTags,
      getCurrentBgmAudio: () => currentBgmAudio,
      getCurrentBgmTrack: () => currentBgmTrack,
      renderBeat, readerClocks, updateState, startSession
    };
  `, context);

  return { context, api: context.api, timers, flushRaf, MockAudio, warnings };
}

test('resolveAudioUrl resolves filenames, paths, and URLs', () => {
  const { api } = loadReaderEnv();

  assert.equal(api.resolveAudioUrl('harbor theme.mp3'), 'audio/harbor theme.mp3');
  assert.equal(api.resolveAudioUrl('harbor theme'), 'audio/harbor theme.mp3');
  assert.equal(api.resolveAudioUrl('audio/harbor theme.mp3'), 'audio/harbor theme.mp3');
  assert.equal(api.resolveAudioUrl('https://example.com/song.ogg'), 'https://example.com/song.ogg');
  assert.equal(api.resolveAudioUrl('/music/track.wav'), '/music/track.wav');
  assert.equal(api.resolveAudioUrl('"harbor theme.mp3"'), 'audio/harbor theme.mp3');
});

test('story completion fades BGM once and stops it after 1.5 seconds', () => {
  const { api, flushRaf } = loadReaderEnv();
  api.playBgm('song.mp3', 0.8, true);
  const audio = api.getCurrentBgmAudio();
  audio.currentTime = 4;
  const completed = { status: 'Completed', sessionId: 'ended', requestedLanguage: 'en', outputEvents: [] };
  api.updateState(completed);
  flushRaf(750);
  assert.equal(audio.volume, 0.4);
  assert.equal(audio.paused, false);
  api.updateState({ ...completed, requestedLanguage: 'ja' }, true);
  flushRaf(750);
  assert.equal(audio.volume, 0);
  assert.equal(audio.paused, true);
  assert.equal(audio.currentTime, 0);
  assert.equal(api.getCurrentBgmAudio(), null);
});

test('switching the final lyric translation preserves BGM and the original display expiry', () => {
  const { api, timers, flushRaf } = loadReaderEnv();
  const primary = { content: 'Attention, please.', requestedLanguage: 'en', actualLanguage: 'en' };
  const line = {
    kind: 'Content', sessionId: 'ended', sequence: 1, trackId: 'lyrics', isMain: false,
    token: { sessionId: 'ended', presentationId: 1 },
    payload: { stepType: 0, text: { primary }, tags: [
      { name: 'playBgm', positionalArgs: ['phosphorescence.mp3'], namedArgs: {} },
      { name: 'duration', namedArgs: { seconds: 2 } }
    ] }
  };
  const complete = { status: 'Completed', sessionId: 'ended', requestedLanguage: 'en' };
  api.updateState({ ...complete, outputEvents: [line] });
  const audio = api.getCurrentBgmAudio();
  const [id, expiry] = [...timers].find(([, timer]) => timer.delay === 2000);
  flushRaf(1900);
  api.updateState({ ...complete, requestedLanguage: 'zh', outputEvents: [{
    ...line, kind: 'LanguageRefresh', languageChange: 1, sequence: 2,
    payload: { ...line.payload, text: {
      primary, secondary: { content: '各位旅客请注意。', requestedLanguage: 'zh', actualLanguage: 'zh' }
    } }
  }] }, true);
  assert.equal(api.getCurrentBgmAudio(), audio);
  assert.equal(audio.playCalls, 1);
  assert.equal(audio.paused, false);
  assert.equal(audio.volume, 0.8);
  assert.equal(timers.get(id), expiry);

  timers.delete(id);
  expiry.fn();
  flushRaf(750);
  assert.equal(audio.paused, false);
  assert.equal(audio.volume, 0.4);
  flushRaf(750);
  assert.equal(audio.paused, true);
  assert.equal(api.getCurrentBgmAudio(), null);
});

test('replay during the completion fade starts BGM from the beginning', async () => {
  const { api, context, flushRaf } = loadReaderEnv();
  api.playBgm('song.mp3', 0.8, true);
  const previous = api.getCurrentBgmAudio();
  previous.currentTime = 4;
  api.updateState({ status: 'Completed', sessionId: 'ended', requestedLanguage: 'en', outputEvents: [] });
  flushRaf(650);
  context.window.KtoryWasm = { start: async () => ({
    status: 'SuspendedAtBeat', sessionId: 'replay', presentationId: 1, requestedLanguage: 'en',
    payload: { stepType: 1, tags: [{ name: 'playBgm', positionalArgs: ['song.mp3'], namedArgs: { loop: true } }] }
  }) };
  await api.startSession('#.playBgm(song.mp3, loop=true)');
  const replayed = api.getCurrentBgmAudio();
  assert.notEqual(replayed, previous);
  assert.equal(previous.paused, true);
  assert.equal(replayed.currentTime, 0);
  flushRaf(1500);
  assert.equal(replayed.paused, false);
  assert.equal(replayed.volume, 0.8);
});

test('playBgm plays once by default with the requested volume', () => {
  const { api, MockAudio } = loadReaderEnv();

  api.processAudioTags([
    { name: 'playBgm', positionalArgs: ['phosphorescence.mp3'], namedArgs: { volume: 0.5 } }
  ]);

  const currentAudio = api.getCurrentBgmAudio();
  assert.ok(currentAudio instanceof MockAudio);
  assert.equal(currentAudio.src, 'audio/phosphorescence.mp3');
  assert.equal(currentAudio.loop, false);
  assert.equal(currentAudio.volume, 0.5);
  assert.equal(currentAudio.paused, false);
});

test('the bundled opening plays its shipped BGM at 0.6 on loop', () => {
  const { api } = loadReaderEnv();
  api.renderBeat({ stepType: 'Directive', tags: [
    { name: 'playBgm', positionalArgs: ['phosphorescence.mp3'], namedArgs: { volume: 0.6, loop: true } }
  ] });

  const audio = api.getCurrentBgmAudio();
  assert.equal(audio.src, 'audio/phosphorescence.mp3');
  assert.ok(fs.statSync(path.resolve(__dirname, '../../src/Ktory.WebReader/wwwroot', audio.src)).isFile());
  assert.equal(audio.loop, true);
  assert.equal(audio.volume, 0.6);
  assert.equal(audio.paused, false);
});

test('playBgm defaults to 0.8 each time and updates the same player without seeking', () => {
  const { api, MockAudio } = loadReaderEnv();
  const play = namedArgs => api.processAudioTags([
    { name: 'playBgm', namedArgs: { track: 'song.mp3', ...namedArgs } }
  ]);
  play({});
  const audio = api.getCurrentBgmAudio();
  assert.equal(audio.volume, 0.8);
  assert.equal(audio.loop, false);
  audio.currentTime = 12.5;

  play({ volume: 0.3, loop: true });
  assert.equal(audio.volume, 0.3);
  assert.equal(audio.loop, true);
  play({});
  assert.equal(api.getCurrentBgmAudio(), audio);
  assert.equal(audio.volume, 0.8);
  assert.equal(audio.loop, false);
  assert.equal(audio.currentTime, 12.5);
  assert.equal(MockAudio.instances.length, 1);
});

test('obsolete BGM names do not affect playback', () => {
  const { api, MockAudio, warnings } = loadReaderEnv();
  api.processAudioTags([
    { name: 'bgm', positionalArgs: ['song.mp3'] },
    { name: 'play_bgm', positionalArgs: ['song.mp3'] }
  ], 3);
  assert.equal(MockAudio.instances.length, 0);

  api.playBgm('song.mp3');
  const audio = api.getCurrentBgmAudio();
  api.processAudioTags([
    ...['bgmVolume', 'set_bgm_volume', 'fadeBgm', 'fade_bgm'].map(name => ({ name, positionalArgs: [0.2] })),
    { name: 'pause_bgm' },
    { name: 'stop_bgm' }
  ], 4);
  assert.equal(api.getCurrentBgmAudio(), audio);
  assert.equal(audio.volume, 0.8);
  assert.equal(audio.paused, false);
  assert.deepEqual(warnings, []);
});

test('each invalid BGM tag warns with its script line and leaves playback alone', () => {
  const { api, warnings } = loadReaderEnv();
  api.playBgm('song.mp3');
  const audio = api.getCurrentBgmAudio();
  const invalid = [
    { name: 'playBgm', namedArgs: { file: 'another.mp3', vol: 0.2 } },
    { name: 'playBgm' },
    { name: 'playBgm', positionalArgs: ['song.mp3', 0.5] },
    { name: 'playBgm', positionalArgs: ['song.mp3'], namedArgs: { volume: 'volume:0.5' } },
    { name: 'setBgmVolume', namedArgs: { volume: 0.2, duration: 2 } },
    { name: 'setBgmVolume', namedArgs: { seconds: 2 } },
    { name: 'setBgmVolume', positionalArgs: [0.2, 2] },
    { name: 'pauseBgm', namedArgs: { seconds: 2 } },
    { name: 'stopBgm', namedArgs: { fade: 2 } }
  ];
  for (const [index, tag] of invalid.entries()) {
    api.renderBeat({ stepType: 'Directive', lineNumber: 20 + index, tags: [tag] });
    assert.equal(warnings.length, index + 1);
    assert.ok(warnings[index].startsWith(`.${tag.name} at line ${20 + index}: `));
    assert.equal(api.getCurrentBgmAudio(), audio);
    assert.equal(audio.volume, 0.8);
    assert.equal(audio.paused, false);
  }
});

test('setBgmVolume updates volume of currently playing track with smooth transition', () => {
  const { api, flushRaf } = loadReaderEnv();

  api.processAudioTags([
    { name: 'playBgm', positionalArgs: ['phosphorescence.mp3'], namedArgs: { volume: 0.5 } }
  ]);

  const currentAudio = api.getCurrentBgmAudio();
  assert.equal(currentAudio.volume, 0.5);

  // Trigger smooth transition over 0.5s to volume 1
  api.processAudioTags([
    { name: 'setBgmVolume', positionalArgs: [1], namedArgs: { seconds: 0.5 } }
  ]);

  // Partial frame at 250ms
  flushRaf(250);
  assert.ok(currentAudio.volume > 0.5 && currentAudio.volume < 1.0);

  // Frame at 600ms (elapsed >= 500ms)
  flushRaf(350);
  assert.equal(currentAudio.volume, 1);
});

test('stopBgm pauses and resets audio', () => {
  const { api } = loadReaderEnv();

  api.processAudioTags([
    { name: 'playBgm', positionalArgs: ['phosphorescence.mp3'], namedArgs: { volume: 0.5 } }
  ]);

  assert.ok(api.getCurrentBgmAudio());

  api.processAudioTags([
    { name: 'stopBgm', positionalArgs: [0], namedArgs: {} }
  ]);

  assert.equal(api.getCurrentBgmAudio(), null);
});

test('audio tags are ignored in VS Code host mode (window.ktoryReaderHost)', () => {
  const { api, MockAudio } = loadReaderEnv(true);

  api.processAudioTags([
    { name: 'playBgm', positionalArgs: ['phosphorescence.mp3'], namedArgs: { volume: 0.5 } },
    { name: 'setBgmVolume', positionalArgs: [1], namedArgs: { seconds: 0.5 } }
  ]);

  assert.equal(MockAudio.instances.length, 0);
  assert.equal(api.getCurrentBgmAudio(), null);
});


test('pausing and resuming BGM retains the real source position while replacement and stop retire it', () => {
  const { api, MockAudio, flushRaf } = loadReaderEnv();
  assert.equal(api.readerClocks.readMusicPosition(), null);
  api.playBgm('first.mp3');
  const first = api.getCurrentBgmAudio();
  first.currentTime = 12.5;
  api.processAudioTags([{ name: 'pauseBgm', positionalArgs: [], namedArgs: {} }]);
  assert.equal(first.paused, true);
  assert.equal(api.readerClocks.readMusicPosition(), 12.5);
  api.playBgm('first.mp3');
  assert.equal(api.getCurrentBgmAudio(), first);
  assert.equal(first.currentTime, 12.5);
  assert.equal(first.paused, false);
  assert.equal(MockAudio.instances.length, 1);
  api.playBgm('second.mp3');
  const second = api.getCurrentBgmAudio();
  second.readyState = 0;
  assert.notEqual(second, first);
  assert.equal(first.paused, true);
  assert.equal(api.readerClocks.readMusicPosition(), null);
  second.readyState = 1;
  second.currentTime = 2;
  assert.equal(api.readerClocks.readMusicPosition(), 2);
  api.processAudioTags([{ name: 'stopBgm', namedArgs: { seconds: 0.5 } }]);
  flushRaf(250);
  assert.equal(api.readerClocks.readMusicPosition(), 2);
  flushRaf(250);
  assert.equal(api.readerClocks.readMusicPosition(), null);
});


test('late media errors cannot revive replaced BGM and fallback is attempted only once', () => {
  const { api } = loadReaderEnv();
  api.playBgm('old.mp3');
  const old = api.getCurrentBgmAudio();
  api.playBgm('new.mp3');
  const current = api.getCurrentBgmAudio();
  old.onerror();
  assert.equal(old.paused, true);
  assert.equal(old.playCalls, 1);
  assert.equal(api.getCurrentBgmAudio(), current);
  current.onerror();
  assert.equal(current.src, 'new.mp3');
  assert.equal(current.playCalls, 2);
  // Browsers expose an absolute src even when the assigned fallback was relative.
  current.src = 'https://reader.example/new.mp3';
  current.onerror();
  assert.equal(current.playCalls, 2);
  api.stopBgm();
  current.onerror();
  assert.equal(current.paused, true);
  assert.equal(current.playCalls, 2);
});
