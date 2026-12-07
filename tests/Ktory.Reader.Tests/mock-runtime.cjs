function mockReaderRuntime(dispatch) {
  if (!dispatch) return undefined;
  function call(method, args) {
    const supplied = Object.entries(args).filter(([, value]) => value !== undefined);
    return dispatch(method, structuredClone(Object.fromEntries(supplied)));
  }
  return {
    lintSample: script => call('lintSample', { script }),
    start: (script, requestedLocale, entryBlock, secondaryLocale) =>
      call('start', { script, requestedLocale, entryBlock, secondaryLocale }),
    step: (presentationId, sessionId, deltaTime, sourcePositions) =>
      call('step', { presentationId, sessionId, deltaTime, sourcePositions }),
    choice: (choiceId, presentationId, sessionId, deltaTime, sourcePositions) =>
      call('choice', { choiceId, presentationId, sessionId, deltaTime, sourcePositions }),
    setLanguage: (locale, presentationId, sessionId) => call('setLanguage', { locale, presentationId, sessionId }),
    setSecondaryLanguage: (locale, presentationId, sessionId) => call('setSecondaryLanguage', { locale, presentationId, sessionId }),
    advanceClocks: (deltaTime, sessionId, sourcePositions) => call('advanceClocks', { deltaTime, sessionId, sourcePositions })
  };
}

module.exports = { mockReaderRuntime };
