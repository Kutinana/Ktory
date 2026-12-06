export function registerKtoryWasmBridge(dotNetRef) {
  window.__resolveKtoryWasm({
    async start(script, requestedLocale, entryBlock, secondaryLocale = null) {
      const json = await dotNetRef.invokeMethodAsync('StartWithLanguages', script, requestedLocale, entryBlock || null, secondaryLocale);
      return JSON.parse(json);
    },
    async step(expectedPresentationId = null, expectedSessionId = null, deltaTime, sourcePositions = {}) {
      const json = await dotNetRef.invokeMethodAsync(deltaTime === undefined ? 'Step' : 'StepWithClock',
        expectedPresentationId, expectedSessionId, ...(deltaTime === undefined ? [] : [deltaTime, sourcePositions]));
      return JSON.parse(json);
    },
    async choice(choiceId, expectedPresentationId = null, expectedSessionId = null, deltaTime, sourcePositions = {}) {
      const json = await dotNetRef.invokeMethodAsync(deltaTime === undefined ? 'Choice' : 'ChoiceWithClock',
        choiceId, expectedPresentationId, expectedSessionId, ...(deltaTime === undefined ? [] : [deltaTime, sourcePositions]));
      return JSON.parse(json);
    },
    async break(expectedPresentationId = null, expectedSessionId = null, deltaTime, sourcePositions = {}) {
      const json = await dotNetRef.invokeMethodAsync(deltaTime === undefined ? 'Break' : 'BreakWithClock',
        expectedPresentationId, expectedSessionId, ...(deltaTime === undefined ? [] : [deltaTime, sourcePositions]));
      return JSON.parse(json);
    },
    async setLanguage(locale, expectedPresentationId = null, expectedSessionId = null) {
      const json = await dotNetRef.invokeMethodAsync('SetLanguage', locale, expectedPresentationId, expectedSessionId);
      return JSON.parse(json);
    },
    async setSecondaryLanguage(locale, expectedPresentationId = null, expectedSessionId = null) {
      const json = await dotNetRef.invokeMethodAsync('SetSecondaryLanguage', locale, expectedPresentationId, expectedSessionId);
      return JSON.parse(json);
    },
    async reportClockPosition(sourceName, position, sessionId, deltaTime, sourcePositions = {}) {
      return JSON.parse(await dotNetRef.invokeMethodAsync(deltaTime === undefined ? 'ReportClockPosition' : 'ReportClockPositionWithClock',
        sourceName, position, sessionId, ...(deltaTime === undefined ? [] : [deltaTime, sourcePositions])));
    },
    async advanceClocks(deltaTime, sessionId, sourcePositions = {}) {
      return JSON.parse(await dotNetRef.invokeMethodAsync('AdvanceClocksWithSources', deltaTime, sessionId, sourcePositions));
    },
    async getSamples() {
      const json = await dotNetRef.invokeMethodAsync('GetSamples');
      return JSON.parse(json);
    },
    async lintSample(script) {
      return JSON.parse(await dotNetRef.invokeMethodAsync('LintSample', script));
    }
  });
}
