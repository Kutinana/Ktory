const assert = require('node:assert/strict');
const test = require('node:test');
const vm = require('node:vm');
const { loadReaderSource } = require('./reader-source.cjs');
const { mockReaderRuntime } = require('./mock-runtime.cjs');

function reader(dispatch) {
  const elements = new Map();
  const makeElement = () => {
    const classes = new Set();
    return {
      style: {}, dataset: {}, children: [], events: {}, textContent: '', innerHTML: '',
      classList: { add: name => classes.add(name), remove: name => classes.delete(name), contains: name => classes.has(name), toggle() {} },
      appendChild(child) { this.children.push(child); },
      addEventListener(type, listener) { this.events[type] = listener; },
      remove() { this.removed = true; },
      querySelector(selector) {
        if (selector === '.choice-options-list') return this.list ||= makeElement();
        return this.children.find(child => !child.removed && !child.classList.contains('has-selection')) || null;
      },
      querySelectorAll() { return this.list?.children || []; }
    };
  };
  const element = id => {
    if (!elements.has(id)) elements.set(id, makeElement());
    return elements.get(id);
  };
  const context = vm.createContext({
    console, setTimeout, clearTimeout, setInterval, clearInterval,
    document: { body: element('body'), getElementById: element, createElement: makeElement, addEventListener() {} },
    window: { KtoryWasm: mockReaderRuntime(dispatch) }, requestAnimationFrame: fn => fn()
  });
  loadReaderSource(context);
  vm.runInContext(`
    globalThis.updates = [];
    // Test the real request queue and token capture; rendering is verified separately.
    updateState = data => { updates.push(data); state.currentSessionId = data.sessionId;
      state.currentPresentationId = data.presentationId; state.status = data.status; };
    globalThis.api = { state, el, handleAdvanceAction, submitChoice, startSession, renderDiagnostics, renderChoices,
      lintEditorSource: readerEditor.lintEditorSource };
  `, context);
  Object.assign(context.api.state, { status: 'SuspendedAtBeat', currentSessionId: 'session-a', currentPresentationId: 1 });
  return { ...context.api, element, window: context.window, updates: context.updates };
}

test('editor shows project tag diagnostics, uses the current source, and clears warnings after a correction', async () => {
  const script = '#.unlisted';
  const requests = [];
  const r = reader(async (method, body) => {
    requests.push({ method, ...body });
    return [{
      code: 'KTR_W007', line: 1, column: 2, message: "Tag '.unlisted' is not declared."
    }];
  });
  r.el.scriptInput.value = script;
  await r.lintEditorSource(0);
  assert.deepEqual(requests, [{ method: 'lintSample', script }]);
  assert.equal(r.element('editorDiagnostics').hidden, false);
  assert.match(r.element('editorDiagnosticMessages').textContent, /L1:2 .*KTR_W007.*\.unlisted/);

  const corrected = '@tagCheck: off\n' + script;
  r.window.KtoryWasm = { lintSample: async source => {
    assert.equal(source, corrected);
    return [];
  } };
  r.el.scriptInput.value = corrected;
  await r.lintEditorSource(0);
  assert.equal(r.element('editorDiagnostics').hidden, true);
  assert.equal(requests.length, 1);
});

test('WASM click carries the captured session and presentation together', async () => {
  let request;
  const r = reader(async (method, body) => {
    request = { method, body };
    return { sessionId: 'session-a', presentationId: 2, status: 'SuspendedAtBeat' };
  });
  await r.handleAdvanceAction();
  assert.equal(request.method, 'click');
  assert.deepEqual(request.body, { sessionId: 'session-a', presentationId: 1 });
  assert.equal(r.state.currentPresentationId, 2);
});

test('a retained old choice button cannot target a replacement session with the same presentation number', async () => {
  let calls = 0;
  const r = reader(async () => { calls++; throw new Error('must not send'); });
  Object.assign(r.state, { status: 'AwaitingChoice', currentSessionId: 'session-b', currentPresentationId: 1 });
  await r.submitChoice('old-option', 1, 'session-a');
  assert.equal(calls, 0);
  assert.equal(r.state.status, 'AwaitingChoice');
});

test('an old DOM choice listener cannot clear the new menu before its request is rejected', () => {
  let calls = 0;
  const r = reader(async () => { calls++; throw new Error('must not send'); });
  r.state.status = 'AwaitingChoice';
  const menu = { presentationId: 1, options: [{ id: 'option', label: 'Enter', canSelect: true }] };
  r.renderChoices(menu);
  const oldButton = r.state.currentActiveChoiceEl.querySelector('.choice-options-list').children[0];
  r.state.currentSessionId = 'session-b';
  r.renderChoices(menu);
  const current = r.state.currentActiveChoiceEl;
  oldButton.events.click({ stopPropagation() {} });
  assert.equal(r.state.currentActiveChoiceEl, current);
  assert.equal(current.classList.contains('has-selection'), false);
  assert.equal(current.querySelector('.choice-options-list').children[0].disabled, false);
  assert.equal(calls, 0);
});

test('an in-flight response from before restart cannot render into the new session', async () => {
  let release;
  const r = reader(async method => {
    if (method === 'click') return new Promise(resolve => {
      release = () => resolve({ sessionId: 'session-a', presentationId: 2, status: 'SuspendedAtBeat' });
    });
    return { sessionId: 'session-b', presentationId: 1, status: 'SuspendedAtBeat' };
  });
  const old = r.handleAdvanceAction();
  await new Promise(resolve => setImmediate(resolve));
  assert.ok(release);
  const fresh = r.startSession(': new');
  release();
  await Promise.all([old, fresh]);
  assert.equal(r.updates.length, 1);
  assert.equal(r.updates[0].sessionId, 'session-b');
});

test('visible diagnostics show warning text safely and keep ignored input in the background', () => {
  const r = reader();
  r.state.uiLocale = 'zh';
  r.state.diagnostics = [
    { kind: 256, block: 'root', lineNumber: 2, message: '<script>literal warning</script>' },
    { kind: 512, block: 'root', lineNumber: 2, message: 'old input ignored' }
  ];
  r.renderDiagnostics();
  assert.equal(r.el.runtimeDiagnostics.hidden, false);
  assert.equal(r.el.runtimeDiagnosticSummary.textContent, '剧本警告（1）');
  assert.equal(r.el.runtimeDiagnosticMessages.textContent, 'root · L2: <script>literal warning</script>');
  assert.equal(r.el.runtimeDiagnosticMessages.innerHTML, '');

  r.state.uiLocale = 'en';
  r.renderDiagnostics();
  assert.equal(r.el.runtimeDiagnosticSummary.textContent, 'Script Warnings (1)');

  r.state.uiLocale = 'ja';
  r.renderDiagnostics();
  assert.equal(r.el.runtimeDiagnosticSummary.textContent, 'スクリプト警告（1）');

  r.state.diagnostics = [];
  r.renderDiagnostics();
  assert.equal(r.el.runtimeDiagnostics.hidden, true);
});

function editorHarness({ dispatch, host, storage, confirm } = {}) {
  const elements = new Map();
  const windowListeners = new Map();
  const alerts = [];
  const confirms = [];
  let now = 0, nextTimer = 0;
  const timers = new Map();
  const schedule = (fn, delay) => {
    const id = ++nextTimer;
    timers.set(id, { fn, at: now + delay });
    return id;
  };
  const makeElement = (tagName = 'div') => {
    const classes = new Set();
    const el = {
      tagName,
      style: {}, dataset: {}, children: [], events: {}, textContent: '', innerHTML: '', value: '', hidden: false,
      classList: {
        add: (...names) => names.forEach(n => classes.add(n)),
        remove: (...names) => names.forEach(n => classes.delete(n)),
        contains: name => classes.has(name),
        toggle(name, force) {
          const next = force === undefined ? !classes.has(name) : Boolean(force);
          if (next) classes.add(name); else classes.delete(name);
          return next;
        }
      },
      setAttribute(name, value) { this[name] = value; },
      get options() { return this.children.filter(c => c.tagName === 'option'); },
      appendChild(child) { child.parentNode = this; this.children.push(child); },
      addEventListener(type, listener) { this.events[type] = listener; },
      remove() { this.removed = true; },
      click() {
        if (this.events.click) this.events.click({ stopPropagation() {} });
      },
      querySelector() { return null; },
      querySelectorAll() { return []; }
    };
    return el;
  };
  const element = id => {
    if (!elements.has(id)) elements.set(id, makeElement());
    return elements.get(id);
  };
  const confirmFn = message => {
    confirms.push(message);
    return confirm ? Boolean(confirm(message)) : true;
  };
  const context = vm.createContext({
    console, Event,
    alert: message => alerts.push(message),
    confirm: confirmFn,
    localStorage: storage,
    setTimeout: (fn, delay) => schedule(fn, delay),
    clearTimeout: id => timers.delete(id),
    setInterval, clearInterval,
    document: {
      body: element('body'),
      documentElement: { lang: 'en' },
      getElementById: element,
      createElement: makeElement,
      addEventListener() {},
      dispatchEvent() {},
      querySelector: () => null,
      querySelectorAll: () => []
    },
    window: {
      KtoryWasm: {
        ...mockReaderRuntime(dispatch),
        getSamples: async () => (dispatch ? dispatch('getSamples', {}) : {}),
        lintSample: async () => []
      },
      ktoryReaderHost: host,
      confirm: confirmFn,
      addEventListener(type, fn) {
        if (!windowListeners.has(type)) windowListeners.set(type, []);
        windowListeners.get(type).push(fn);
      },
      removeEventListener() {}
    },
    requestAnimationFrame: fn => fn()
  });
  loadReaderSource(context);
  vm.runInContext(`
    updateState = data => {
      state.currentSessionId = data.sessionId || '';
      state.currentPresentationId = data.presentationId || 0;
      state.status = data.status;
    };
    globalThis.api = { state, el, readerEditor, startSession, restartSession, reportSessionError, setupEventListeners };
  `, context);
  return {
    ...context.api,
    element,
    alerts,
    confirms,
    windowListeners,
    window: context.window,
    advanceTimers(ms) {
      now += ms;
      while (true) {
        const due = [...timers.entries()].filter(([, t]) => t.at <= now).sort((a, b) => a[1].at - b[1].at)[0];
        if (!due) break;
        const [id, timer] = due;
        timers.delete(id);
        timer.fn();
      }
    }
  };
}

function memoryStorage(initial = {}) {
  const store = new Map(Object.entries(initial));
  const writes = [];
  return {
    getItem: key => (store.has(key) ? store.get(key) : null),
    setItem: (key, value) => { writes.push([key, String(value)]); store.set(key, String(value)); },
    removeItem: key => store.delete(key),
    _store: store,
    writes
  };
}

test('reader does not persist drafts in browser storage, skips unload prompts, and reloads sample without draft restoration', async () => {
  const storage = memoryStorage({ ktory_editor_draft: ': Stale draft that must be ignored' });
  const samples = { intro: ': Original sample' };
  const r1 = editorHarness({
    storage,
    dispatch: async method => (method === 'getSamples' ? samples : { sessionId: 's1', presentationId: 1, status: 'SuspendedAtBeat' })
  });
  r1.setupEventListeners();
  await r1.readerEditor.populate();
  assert.equal(r1.el.scriptInput.value, ': Original sample');
  assert.equal(r1.windowListeners.get('beforeunload'), undefined);

  // Editing script input does not persist to localStorage
  r1.el.scriptInput.value = ': Temporary preview edit';
  r1.el.scriptInput.events.input();
  r1.advanceTimers(1000);
  assert.deepEqual(storage.writes, []);

  // Reloading loads the sample without restoring any draft
  const r2 = editorHarness({
    storage,
    dispatch: async method => (method === 'getSamples' ? samples : { sessionId: 's2', presentationId: 1, status: 'SuspendedAtBeat' })
  });
  r2.setupEventListeners();
  await r2.readerEditor.populate();
  assert.equal(r2.el.scriptInput.value, ': Original sample');
  assert.deepEqual(storage.writes, []);
});

test('parse and failed upload errors show localized inline banner without alert(), keep current input intact, and support Retry and Reset/Cancel', async () => {
  const storage = memoryStorage();
  const samples = { intro: ': Clean sample' };
  let failStart = true;
  let allowResetConfirm = false;
  const startedScripts = [];
  const r = editorHarness({
    storage,
    confirm: () => allowResetConfirm,
    dispatch: async (method, body) => {
      if (method === 'getSamples') return samples;
      if (method === 'start') {
        startedScripts.push(body.script);
        if (failStart) throw new Error('unexpected token at L1');
        return { sessionId: 'recovered', presentationId: 1, status: 'SuspendedAtBeat', payload: { stepType: 0, content: body.script } };
      }
      return {};
    }
  });
  r.setupEventListeners();
  await r.readerEditor.populate();

  // Localized parse errors in en, ja, zh without window.alert()
  r.el.scriptInput.value = ': broken edit';
  r.state.uiLocale = 'en';
  await r.startSession(r.el.scriptInput.value);
  assert.deepEqual(r.alerts, []);
  assert.equal(r.state.status, 'Error');
  assert.equal(r.el.editorErrorBanner.hidden, false);
  assert.equal(r.el.editorErrorMessage.textContent, 'Parse error: unexpected token at L1');
  assert.equal(r.el.editorDrawer.classList.contains('open'), true);
  assert.equal(r.el.scriptInput.value, ': broken edit');

  r.state.uiLocale = 'ja';
  await r.startSession(r.el.scriptInput.value);
  assert.equal(r.el.editorErrorMessage.textContent, '構文エラー: unexpected token at L1');
  assert.deepEqual(r.alerts, []);

  r.state.uiLocale = 'zh';
  await r.startSession(r.el.scriptInput.value);
  assert.equal(r.el.editorErrorMessage.textContent, '解析错误: unexpected token at L1');
  assert.deepEqual(r.alerts, []);

  // Failed upload shows localized inline error without alert() and leaves current input & sample key intact
  r.state.uiLocale = 'en';
  r.el.scriptInput.value = ': Keep my current input';
  await r.el.fileInputKtr.events.change({
    target: { files: [{ name: 'bad.ktr', text: async () => { throw new Error('read denied'); } }] }
  });
  assert.equal(r.el.editorErrorBanner.hidden, false);
  assert.equal(r.el.editorErrorMessage.textContent, 'Failed to read script file: read denied');
  assert.equal(r.el.scriptInput.value, ': Keep my current input');
  assert.equal(r.state.currentSampleKey, 'intro');
  assert.deepEqual(r.alerts, []);

  // Failed Retry leaves current input intact and re-shows the inline error in open drawer
  await r.el.btnErrorRetry.events.click({ stopPropagation() {} });
  assert.equal(startedScripts.at(-1), ': Keep my current input');
  assert.equal(r.el.scriptInput.value, ': Keep my current input');
  assert.equal(r.el.editorErrorBanner.hidden, false);
  assert.equal(r.el.editorDrawer.classList.contains('open'), true);

  // Canceling Reset leaves current input, error banner, and open drawer intact
  const startsBeforeCancel = startedScripts.length;
  allowResetConfirm = false;
  await r.el.btnErrorReset.events.click({ stopPropagation() {} });
  assert.equal(r.confirms.length, 1);
  assert.equal(r.confirms[0], 'Discard the current script input and reset to the sample?');
  assert.equal(r.el.scriptInput.value, ': Keep my current input');
  assert.equal(r.el.editorErrorBanner.hidden, false);
  assert.equal(r.el.editorDrawer.classList.contains('open'), true);
  assert.equal(startedScripts.length, startsBeforeCancel);

  // Successful Retry recovers playback, closes drawer, and clears banner
  failStart = false;
  r.el.scriptInput.value = ': Fixed script';
  await r.el.btnErrorRetry.events.click({ stopPropagation() {} });
  assert.equal(r.el.editorErrorBanner.hidden, true);
  assert.equal(r.el.editorErrorMessage.textContent, '');
  assert.equal(r.el.editorDrawer.classList.contains('open'), false);
  assert.equal(startedScripts.at(-1), ': Fixed script');
  assert.equal(r.state.status, 'SuspendedAtBeat');

  // Confirming Reset restores active sample, closes drawer, clears banner, and restarts session
  r.el.scriptInput.value = ': Modified before reset';
  allowResetConfirm = true;
  await r.el.btnErrorReset.events.click({ stopPropagation() {} });
  assert.equal(r.confirms.length, 2);
  assert.equal(r.el.scriptInput.value, ': Clean sample');
  assert.equal(startedScripts.at(-1), ': Clean sample');
  assert.equal(r.el.editorErrorBanner.hidden, true);
  assert.equal(r.el.editorDrawer.classList.contains('open'), false);
});

test('embedded host routes parse and upload errors to ktoryReaderHost.onError without opening editor', async () => {
  const hostErrors = [];
  const storage = memoryStorage({ ktory_editor_draft: ': Should not restore in host' });
  const r = editorHarness({
    storage,
    host: { onError: msg => hostErrors.push(msg) },
    dispatch: async method => {
      if (method === 'start') throw new Error('host parse fail');
      return {};
    }
  });
  r.setupEventListeners();
  r.state.uiLocale = 'en';
  await r.readerEditor.populate();
  assert.equal(r.el.scriptInput.value, '');

  await r.startSession(': broken');
  assert.deepEqual(hostErrors, ['Parse error: host parse fail']);
  assert.deepEqual(r.alerts, []);
  assert.equal(r.el.editorDrawer.classList.contains('open'), false);

  await r.el.fileInputKtr.events.change({
    target: { files: [{ name: 'bad.ktr', text: async () => { throw new Error('host upload fail'); } }] }
  });
  assert.deepEqual(hostErrors, ['Parse error: host parse fail', 'Failed to read script file: host upload fail']);
  assert.deepEqual(r.alerts, []);
  assert.equal(r.el.editorDrawer.classList.contains('open'), false);
});


