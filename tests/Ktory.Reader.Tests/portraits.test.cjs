const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');
const vm = require('node:vm');
const { loadReaderSource } = require('./reader-source.cjs');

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
    children,
    appendChild: child => { children.push(child); return child; },
    querySelector: () => makeElement('div'),
    querySelectorAll: () => [],
    offsetWidth: 100
  };
  return el;
}

function loadReaderEnv() {
  const elements = {};
  const timers = new Map();
  let nextId = 0;
  const element = id => elements[id] || (elements[id] = makeElement('div'));

  const warnings = [];
  const context = vm.createContext({
    console: { ...console, warn: message => warnings.push(message) },
    Event: class { constructor(type) { this.type = type; } },
    document: {
      body: element('body'),
      getElementById: element,
      createElement: tag => makeElement(tag),
      addEventListener() {},
      dispatchEvent() {}
    },
    window: {},
    setTimeout: (fn, delay) => {
      const id = ++nextId;
      timers.set(id, { fn, delay });
      return id;
    },
    clearTimeout: id => timers.delete(id),
    setInterval: () => ++nextId,
    clearInterval: () => {},
    requestAnimationFrame: fn => fn()
  });

  loadReaderSource(context);
  vm.runInContext(`
    globalThis.api = {
      state, el, portraitState,
      extractPortraitsFromTags, updatePortraits, updateSlot, clearAllPortraits,
      renderBeat: payload => renderBeat(prepareReaderPayload(payload))
    };
  `, context);

  return { context, api: context.api, timers, warnings };
}

test('extractPortraitsFromTags extracts positional and named portraits', () => {
  const { api } = loadReaderEnv();

  // Positional 2-args
  const res1 = api.extractPortraitsFromTags([
    { name: 'portrait', positionalArgs: ['hakumei', 'left'], namedArgs: {} },
    { name: 'portrait', positionalArgs: ['phos', 'right'], namedArgs: {} }
  ]);
  assert.equal(res1.left?.id, 'hakumei');
  assert.equal(res1.left?.src, 'portraits/hakumei.webp');
  assert.equal(res1.right?.id, 'phos');
  assert.equal(res1.right?.src, 'portraits/phos.webp');
  for (const { src } of [res1.left, res1.right]) {
    assert.ok(fs.statSync(path.resolve(__dirname, '../../src/Ktory.Reader/wwwroot', src)).isFile());
  }

  // Named arguments
  const res2 = api.extractPortraitsFromTags([
    { name: 'portrait', positionalArgs: [], namedArgs: { id: 'hakumei', side: 'left' } }
  ]);
  assert.equal(res2.left?.id, 'hakumei');
  assert.equal(res2.right, null);

  const res3 = api.extractPortraitsFromTags([
    { name: 'portrait', positionalArgs: ['phos'] },
    { name: 'portrait', positionalArgs: ['none', 'right'] }
  ]);
  assert.equal(res3.left?.id, 'phos');
  assert.equal(res3.right, null);
});

test('obsolete portrait names do not change slots or trigger argument warnings', () => {
  const { api, warnings } = loadReaderEnv();
  api.renderBeat({ stepType: 'Directive', lineNumber: 6, tags: [
    { name: 'portrait', positionalArgs: ['phos'] }
  ] });
  api.renderBeat({ stepType: 'Directive', lineNumber: 7, tags:
    ['char', 'portraitLeft', 'portraitRight', 'portrait_left', 'portrait_right'].map(name => ({
      name, positionalArgs: ['hakumei', 'right']
    }))
  });
  assert.equal(api.portraitState.left.id, 'phos');
  assert.equal(api.portraitState.right.id, null);
  assert.deepEqual(warnings, []);
});

test('only none hides a slot and invalid portrait arguments warn with the line number', () => {
  const { api, warnings } = loadReaderEnv();
  for (const id of ['hide', 'clear', 'off']) {
    assert.equal(api.extractPortraitsFromTags([{ name: 'portrait', positionalArgs: [id] }]).left.id, id);
  }
  api.renderBeat({ stepType: 'Directive', lineNumber: 12, tags: [
    { name: 'portrait', positionalArgs: ['hakumei'], namedArgs: { slot: 'right' } },
    { name: 'portrait', positionalArgs: ['right', 'phos'] },
    { name: 'portrait', namedArgs: { side: 'left' } }
  ] });
  assert.deepEqual(warnings, [
    ".portrait at line 12: Unknown argument 'slot'.",
    ".portrait at line 12: Expected 'side' to be left or right.",
    ".portrait at line 12: Expected a non-empty 'id'."
  ]);
  assert.equal(api.portraitState.left.id, null);
  assert.equal(api.portraitState.right.id, null);
});

test('updateSlot applies entering then active classes on appearance, exiting on clear', () => {
  const { api, timers } = loadReaderEnv();
  const slotEl = api.el.portraitSlotLeft;

  // 1. Initial display triggers entering then active
  api.updateSlot('left', slotEl, { id: 'hakumei', src: 'portraits/hakumei.webp' });
  assert.ok(slotEl.classList.contains('active'));
  assert.ok(slotEl.innerHTML.includes('portraits/hakumei.webp'));

  // 2. Same portrait does not re-trigger enter animation
  api.updateSlot('left', slotEl, { id: 'hakumei', src: 'portraits/hakumei.webp' });
  assert.ok(slotEl.classList.contains('active'));

  // 3. Clear/absence triggers exiting (in-place fade-out)
  api.updateSlot('left', slotEl, null);
  assert.ok(!slotEl.classList.contains('active'));
  assert.ok(slotEl.classList.contains('exiting'));

  // 4. Timer expiry clears exiting class
  for (const timer of Array.from(timers.values())) {
    timer.fn();
  }
  assert.ok(!slotEl.classList.contains('exiting'));
  assert.equal(slotEl.innerHTML, '');
});

test('renderBeat updates portraits per beat and fades out omitted slots', () => {
  const { api } = loadReaderEnv();
  const leftSlot = api.el.portraitSlotLeft;
  const rightSlot = api.el.portraitSlotRight;

  // Beat 1: hakumei appears on left
  api.renderBeat({
    stepType: 0,
    speaker: '薄明',
    content: '你好，磷光。',
    tags: [{ name: 'portrait', positionalArgs: ['hakumei', 'left'], namedArgs: {} }]
  });
  assert.ok(leftSlot.classList.contains('active'));
  assert.ok(!rightSlot.classList.contains('active'));

  // Beat 2: phos appears on right; hakumei not specified so fades out
  api.renderBeat({
    stepType: 0,
    speaker: '磷光',
    content: '你好，薄明。',
    tags: [{ name: 'portrait', positionalArgs: ['phos', 'right'], namedArgs: {} }]
  });
  assert.ok(leftSlot.classList.contains('exiting'));
  assert.ok(rightSlot.classList.contains('active'));
});

test('directives preserve portraits unless tagged, and an empty text anchor resets them', () => {
  const { api } = loadReaderEnv();
  const beat = (stepType, content, tags) => api.renderBeat({ stepType, content, tags });
  beat('Text', 'hello', [
    { name: 'portrait', positionalArgs: ['hakumei', 'left'] },
    { name: 'portrait', positionalArgs: ['phos', 'right'] }
  ]);
  beat('Directive', '', [{ name: 'setBgmVolume', positionalArgs: [1], namedArgs: { seconds: 1.5 } }]);
  assert.equal(api.portraitState.left.id, 'hakumei');
  assert.equal(api.portraitState.right.id, 'phos');

  beat('Directive', '', [{ name: 'portrait', namedArgs: { id: 'phos', side: 'left' } }]);
  assert.equal(api.portraitState.left.id, 'phos');
  assert.equal(api.portraitState.right.id, null);

  beat('Text', '', [{ name: 'portrait', positionalArgs: ['hakumei', 'right'] }]);
  assert.equal(api.portraitState.left.id, null);
  assert.equal(api.portraitState.right.id, 'hakumei');

  beat('Text', '', []);
  assert.equal(api.portraitState.right.id, null);
});

test('dialogue renders the speaker without a custom emotion badge', () => {
  const { api } = loadReaderEnv();
  api.renderBeat({ stepType: 'Text', speaker: 'Alice', content: 'hello', tags: [
    { name: 'emotion', positionalArgs: ['smile'] }
  ] });
  const passage = api.el.storyStream.children.at(-1);
  assert.match(passage.innerHTML, /speaker-name">Alice/);
  assert.doesNotMatch(passage.innerHTML, /speaker-emotion-tag|smile/);
});

test('portraits are skipped in VS Code extension environment (window.ktoryReaderHost present)', () => {
  const { context, api } = loadReaderEnv();
  context.window.ktoryReaderHost = {};
  const leftSlot = api.el.portraitSlotLeft;
  const rightSlot = api.el.portraitSlotRight;

  api.renderBeat({
    stepType: 0,
    speaker: '薄明',
    content: '你好，磷光。',
    tags: [{ name: 'portrait', positionalArgs: ['hakumei', 'left'], namedArgs: {} }]
  });

  assert.equal(leftSlot.classList.contains('active'), false);
  assert.equal(leftSlot.innerHTML, '');
  assert.equal(rightSlot.classList.contains('active'), false);
});

