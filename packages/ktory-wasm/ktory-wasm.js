const defaultWasmUrl = new URL('./ktory_wasm.wasm', import.meta.url);
const defaultSamplesUrl = new URL('./samples.json', import.meta.url);

async function fetchAsset(url) {
  const response = await fetch(url);
  if (!response.ok) throw new Error(`Could not load ${url} (HTTP ${response.status})`);
  return response;
}

function declarationJson(declarations) {
  return typeof declarations === 'string' ? declarations : JSON.stringify(declarations ?? null);
}

function optionalClock(deltaTime, sourcePositions) {
  return deltaTime === undefined ? [] : [deltaTime, sourcePositions];
}

export async function createKtoryWasm(source = defaultWasmUrl) {
  const bytes = typeof source === 'string' || source instanceof URL
    ? await (await fetchAsset(source)).arrayBuffer()
    : source;
  const { instance } = await WebAssembly.instantiate(bytes);
  const wasm = instance.exports;
  const encoder = new TextEncoder();
  const decoder = new TextDecoder();

  function invoke(name, strings, prefix = []) {
    const buffers = [];
    try {
      for (const string of strings) {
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
        if (typeof json?.error === 'string') throw new Error(json.error);
        return json;
      } finally {
        wasm.dealloc(ptr, length);
      }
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

      function call(method, args = []) {
        if (!handle) throw new Error('No active session.');
        return invoke('session_invoke', [JSON.stringify({ method, args })], [handle]);
      }

      return {
        // 1 is TreatUnknownAsTrue, the standalone Reader's default.
        async start(script, requestedLocale = null, entryBlock = null, secondaryLocale = null, conditionMode = 1) {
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

export async function createReaderWasm(source, samplesUrl = defaultSamplesUrl) {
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
