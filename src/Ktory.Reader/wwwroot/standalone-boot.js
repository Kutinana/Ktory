if (window.__applyInitialLocale) window.__applyInitialLocale();

if (!window.ktoryReaderHost) {
  import(window.__ktoryReaderAssetUrl('ktory-wasm.js'))
    .then(({ createReaderWasm }) => createReaderWasm())
    .then(window.__resolveKtoryWasm, error => {
      reportSessionError(error.message || String(error));
      window.__rejectKtoryWasm(error);
    });
}
