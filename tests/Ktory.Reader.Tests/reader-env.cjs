const fs = require('node:fs/promises');
const assert = require('node:assert/strict');
const path = require('node:path');
const vm = require('node:vm');
const { pathToFileURL } = require('node:url');
const { loadReaderSource } = require('./reader-source.cjs');
const { mockReaderRuntime } = require('./mock-runtime.cjs');

function element(tagName = 'div') {
  const classes = new Set();
  const children = [];
  const parts = new Map();
  return {
    style: {}, dataset: {}, children, events: {}, textContent: '', hidden: false, tagName,
    classList: {
      add: (...names) => names.forEach(name => classes.add(name)),
      remove: (...names) => names.forEach(name => classes.delete(name)),
      contains: name => classes.has(name),
      toggle() {}
    },
    setAttribute(name, value) { this[name] = value; },
    get options() { return children.filter(child => child.tagName === 'option'); },
    get value() { return this.storedValue ?? this.options[0]?.value ?? ''; },
    set value(value) { this.storedValue = value; },
    set className(value) { value.split(' ').forEach(name => classes.add(name)); },
    set innerHTML(value) {
      this.html = value;
      children.length = 0;
      parts.clear();
      for (const match of value.matchAll(/class="([^"]+)"/g)) {
        const child = element();
        child.className = match[1];
        for (const name of match[1].split(' ')) parts.set(`.${name}`, child);
      }
    },
    get innerHTML() { return this.html || ''; },
    appendChild(child) { child.parentNode = this; children.push(child); },
    addEventListener(type, listener) { this.events[type] = listener; },
    remove() {
      this.removed = true;
      if (this.parentNode && Array.isArray(this.parentNode.children)) {
        const idx = this.parentNode.children.indexOf(this);
        if (idx !== -1) this.parentNode.children.splice(idx, 1);
      }
    },
    querySelector(selector) {
      if (parts.has(selector)) return parts.get(selector);
      const classes = selector.startsWith('.') ? selector.split('.').filter(Boolean) : null;
      if (classes) {
        return children.find(child => !child.removed && classes.every(c => child.classList.contains(c))) || null;
      }
      return null;
    },
    querySelectorAll(selector) {
      if (selector === '.choice-card-btn') return parts.get('.choice-options-list')?.children || [];
      const classes = selector.startsWith('.') ? selector.split('.').filter(Boolean) : null;
      if (classes) {
        return children.filter(child => !child.removed && classes.every(c => child.classList.contains(c)));
      }
      return [];
    }
  };
}

function reader(dispatch, host, { runtime } = {}) {
  let now = 0, nextTimer = 0;
  const timers = new Map();
  const elements = new Map();
  const windowListeners = new Map();
  const alerts = [];
  const getElement = id => {
    if (!elements.has(id)) elements.set(id, element());
    return elements.get(id);
  };
  const schedule = (fn, delay, repeat) => {
    const id = ++nextTimer;
    timers.set(id, { fn, delay, repeat, at: now + delay });
    return id;
  };
  const context = vm.createContext({
    console, Event,
    alert: message => alerts.push(message),
    performance: { now: () => now },
    window: {
      KtoryWasm: runtime ?? mockReaderRuntime(dispatch), ktoryReaderHost: host,
      addEventListener(type, fn) {
        if (!windowListeners.has(type)) windowListeners.set(type, []);
        windowListeners.get(type).push(fn);
      }
    },
    document: {
      body: element(), documentElement: { lang: 'en' },
      getElementById: getElement, createElement: element, addEventListener() {}, dispatchEvent() {}, querySelector: () => null,
      querySelectorAll: () => []
    },
    setTimeout: (fn, delay) => schedule(fn, delay, false),
    setInterval: (fn, delay) => schedule(fn, delay, true),
    clearTimeout: id => timers.delete(id), clearInterval: id => timers.delete(id),
    requestAnimationFrame: fn => fn()
  });
  loadReaderSource(context);
  vm.runInContext(`
    globalThis.effects = []; globalThis.choices = [];
    const realSubmitChoice = submitChoice;
    submitChoice = (...args) => choices.push(args);
    const stageResets = [];
    let lastSequence = -1, stageSession, presented, music;
    if (!window.ktoryReaderHost) readerStage = {
      receive(snapshot, refresh) {
        if (stageSession !== snapshot.sessionId) {
          stageSession = snapshot.sessionId;
          lastSequence = -1;
          presented = undefined;
        }
        if (snapshot.outputEvents) {
          for (const event of snapshot.outputEvents) {
            if (event.sequence <= lastSequence) continue;
            lastSequence = event.sequence;
            if (event.kind === 0 || event.kind === 'Content') effects.push('stage');
          }
        } else if (!refresh && snapshot.status === 'SuspendedAtBeat' &&
            (presented !== snapshot.presentationId || !effects.length)) {
          effects.push('stage');
          presented = snapshot.presentationId;
        }
      },
      reset(seconds = 0) {
        stageResets.push(seconds);
        stageSession = undefined;
      },
      time() {
        return music && music.readyState >= 1 && !music.error && !music.ended &&
          Number.isFinite(music.currentTime) ? music.currentTime : null;
      },
      finish() {}, holdRemaining() { return 0; }, unlock() {}
    };
    globalThis.api = { state, el, updateState, changeInterfaceLanguage, changeLanguage, changeSecondaryLanguage, startSession, setupEventListeners,
      renderChoices, newEpoch: () => currentSessionEpoch++, window, multiTrackReader,
      handleAdvanceAction, enqueueSessionOp, toggleAutoPlay, renderTextValue,
      setMusicPlayer: audio => { music = audio; }, stageResets,
      realRouting: () => { submitChoice = realSubmitChoice; },
      flush: async () => { for (let i = 0; i < 10; i++) await sessionOpChain; } };
  `, context);
  function runNextTimer(end) {
    const due = [...timers.entries()].filter(([, timer]) => timer.at <= end)
      .sort((a, b) => a[1].at - b[1].at)[0];
    if (!due) return false;
    const [id, timer] = due;
    now = timer.at;
    if (timer.repeat) timer.at += timer.delay;
    else timers.delete(id);
    timer.fn();
    return true;
  }

  return {
    ...context.api, alerts, effects: context.effects, choices: context.choices,
    pressKey(code) {
      for (const fn of windowListeners.get('keydown') || [])
        fn({ code, target: { tagName: 'BODY', closest: () => null }, preventDefault() {} });
    },
    tick(seconds) {
      const end = now + seconds * 1000;
      while (runNextTimer(end)) {}
      now = end;
    },
    async tickRuntime(seconds) {
      const end = now + seconds * 1000;
      await new Promise(resolve => setImmediate(resolve));
      while (runNextTimer(end)) {
        // Flush WASM promises between browser timer tasks. A queued operation
        // can itself schedule a zero-delay timer to yield to the browser.
        await new Promise(resolve => setImmediate(resolve));
      }
      now = end;
      await this.flush();
    }
  };
}

let wasmRuntime;

async function readerWithWasm(t, host, options) {
  if (!wasmRuntime) {
    wasmRuntime = (async () => {
      const site = path.resolve(__dirname, '../../artifacts/reader/wwwroot');
      const wasm = await fs.readFile(path.join(site, 'ktory_wasm.wasm'));
      const { createKtoryWasm } = await import(pathToFileURL(path.join(site, 'ktory-wasm.js')));
      return createKtoryWasm(wasm);
    })();
  }
  try {
    const runtime = (await wasmRuntime).createSession({ frozenViews: true });
    const r = reader(undefined, host, { ...options, runtime });
    t.after(() => {
      runtime.dispose();
      assert.deepEqual(r.alerts, [], 'Reader runtime reported an error');
    });
    return r;
  } catch (error) {
    if (process.env.CI || error.code !== 'ENOENT') throw error;
    t.skip('Run node scripts/build-reader.mjs to assemble the reader WASM.');
  }
}

module.exports = { reader, readerWithWasm };
