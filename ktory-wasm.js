const defaultWasmUrl = new URL('./ktory_wasm.wasm', import.meta.url);
const readerCatalog = './samples.json';

export class KtoryError extends Error {
  constructor(code, message, options) {
    super(message, options);
    this.name = 'KtoryError';
    this.code = code;
  }
}

function serialize(value) {
  try {
    return JSON.stringify(value, (_key, item) => {
      if (typeof item === 'number' && !Number.isFinite(item)) {
        throw new TypeError('Expected a finite number.');
      }
      return item;
    });
  } catch (cause) {
    throw new KtoryError('INVALID_ARGUMENT', cause.message, { cause });
  }
}

async function fetchAsset(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`Could not load ${url} (HTTP ${response.status})`);
  return response;
}

function declarationJson(declarations) {
  return typeof declarations === 'string' ? declarations : serialize(declarations ?? null);
}

function optionalClock(deltaTime, sourcePositions) {
  return deltaTime === undefined ? [] : [deltaTime, sourcePositions];
}

export async function createKtoryWasm(source = defaultWasmUrl, defaultConditionMode = 1) {
  let wasm;
  try {
    const bytes = typeof source === 'string' || source instanceof URL
      ? await (await fetchAsset(source)).arrayBuffer()
      : source;
    const { instance } = await WebAssembly.instantiate(bytes);
    wasm = instance.exports;
    if (!(wasm.memory instanceof WebAssembly.Memory) || [
      'alloc', 'dealloc', 'lint', 'lint_with_declarations', 'lint_with_project_declarations',
      'session_create', 'session_dispose', 'session_invoke',
    ].some(name => typeof wasm[name] !== 'function')) {
      throw new Error('Expected the Ktory WebAssembly module.');
    }
  } catch (cause) {
    throw new KtoryError('WASM_LOAD', cause.message, { cause });
  }
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  function invoke(name, strings, prefix = []) {
    const buffers = [];
    try {
      for (const string of strings) {
        if (typeof string !== 'string') throw new KtoryError('INVALID_ARGUMENT', 'Expected a string.');
        const bytes = encoder.encode(string);
        const ptr = wasm.alloc(bytes.length) >>> 0;
        buffers.push([ptr, bytes.length]);
        new Uint8Array(wasm.memory.buffer, ptr, bytes.length).set(bytes);
      }

      // The ABI packs the pointer into the low 32 bits and the length into the high 32 bits.
      const packed = wasm[name](...prefix, ...buffers.flat());
      const ptr = Number(packed & 0xFFFFFFFFn);
      const length = Number(BigInt.asUintN(64, packed) >> 32n);
      try {
        const json = JSON.parse(decoder.decode(new Uint8Array(wasm.memory.buffer, ptr, length)));
        if (typeof json?.error === 'string') {
          const code = name === 'session_invoke' ? 'SESSION' : 'INVALID_ARGUMENT';
          throw new KtoryError(code, json.error);
        }
        return json;
      } finally {
        wasm.dealloc(ptr, length);
      }
    } catch (cause) {
      if (cause instanceof KtoryError) throw cause;
      throw new KtoryError('WASM_RUNTIME', cause.message, { cause });
    } finally {
      for (const [ptr, length] of buffers) wasm.dealloc(ptr, length);
    }
  }

  const runtime = {
    lint(script) {
      return invoke('lint', [script]);
    },
    lintWithDeclarations(script, declarations) {
      return invoke('lint_with_declarations', [script, declarationJson(declarations)]);
    },
    lintWithProjectDeclarations(script, declarations) {
      return invoke('lint_with_project_declarations', [script, declarationJson(declarations)]);
    },
    createSession() {
      let handle = wasm.session_create() >>> 0;

      if (!handle) throw new KtoryError('SESSION', 'Session limit reached.');

      function requireHandle() {
        if (!handle) throw new KtoryError('DISPOSED', 'No active session.');
      }

      function call(method, args = []) {
        requireHandle();
        return invoke('session_invoke', [serialize({ method, args })], [handle]);
      }

      return {
        async start(script, requestedLocale = null, entryBlock = null, secondaryLocale = null, conditionMode = defaultConditionMode) {
          if (![0, 1, 2].includes(conditionMode)) {
            throw new KtoryError('INVALID_ARGUMENT', 'Expected condition mode 0, 1 or 2.');
          }
          return call('start', [script, requestedLocale, entryBlock || null, secondaryLocale, conditionMode]);
        },
        async step(expectedPresentationId = null, expectedSessionId = null, deltaTime, sourcePositions = {}) {
          return call('step', [expectedPresentationId, expectedSessionId, ...optionalClock(deltaTime, sourcePositions)]);
        },
        async choice(choiceId, expectedPresentationId = null, expectedSessionId = null, deltaTime, sourcePositions = {}) {
          return call('choice', [choiceId, expectedPresentationId, expectedSessionId, ...optionalClock(deltaTime, sourcePositions)]);
        },
        async break(expectedPresentationId = null, expectedSessionId = null, deltaTime, sourcePositions = {}) {
          return call('break', [expectedPresentationId, expectedSessionId, ...optionalClock(deltaTime, sourcePositions)]);
        },
        async setLanguage(locale, expectedPresentationId = null, expectedSessionId = null) {
          return call('setLanguage', [locale, expectedPresentationId, expectedSessionId]);
        },
        async setSecondaryLanguage(locale, expectedPresentationId = null, expectedSessionId = null) {
          return call('setSecondaryLanguage', [locale, expectedPresentationId, expectedSessionId]);
        },
        async reportClockPosition(sourceName, position, sessionId, deltaTime, sourcePositions = {}) {
          return call('reportClockPosition', [sourceName, position, sessionId, ...optionalClock(deltaTime, sourcePositions)]);
        },
        async advanceClocks(deltaTime, sessionId, sourcePositions) {
          return call('advanceClocks', sourcePositions === undefined
            ? [deltaTime, sessionId] : [deltaTime, sessionId, sourcePositions]);
        },
        async exportSnapshot() {
          return call('exportSnapshot');
        },
        async restoreSnapshot(snapshot) {
          return call('restoreSnapshot', [snapshot]);
        },
        async provideEvaluations(expectedSessionId, answers = null) {
          return call('provideEvaluations', [expectedSessionId, answers]);
        },
        async lint(script) {
          requireHandle();
          return runtime.lint(script);
        },
        dispose() {
          if (handle) wasm.session_dispose(handle);
          handle = 0;
        }
      };
    }
  };
  return runtime;
}

export async function createReaderWasm(source, samplesUrl = new URL(readerCatalog, import.meta.url)) {
  const [runtime, { samples, declarations }] = await Promise.all([
    createKtoryWasm(source),
    fetchAsset(samplesUrl).then(response => response.json())
  ]);
  return {
    ...runtime.createSession(),
    async getSamples() {
      return { ...samples };
    },
    async lintSample(script) {
      return runtime.lintWithDeclarations(script, declarations).scriptDiagnostics;
    }
  };
}
