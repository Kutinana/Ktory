const base = new URL('./highlighting/', import.meta.url);

function loadScript(name) {
  return new Promise((resolve, reject) => {
    const script = document.createElement('script');
    script.src = new URL(name, base).href;
    script.onload = resolve;
    script.onerror = () => reject(new Error(`Cannot load ${name}`));
    document.head.append(script);
  });
}

async function loadHighlighting() {
  const input = document.getElementById('scriptInput');
  const output = document.getElementById('scriptHighlight');
  if (!input || !output) return;
  try {
    const [{ createKtoryHighlighter }, grammar, wasm] = await Promise.all([
      import('./highlighting/renderer.mjs'),
      fetch(new URL('ktory.tmLanguage.json', base)).then(r => { if (!r.ok) throw new Error('Grammar unavailable'); return r.json(); }),
      fetch(new URL('onig.wasm', base)).then(r => { if (!r.ok) throw new Error('Tokenizer unavailable'); return r.arrayBuffer(); }),
      loadScript('textmate.js'),
      loadScript('oniguruma.js')
    ]);
    await window.onig.loadWASM(wasm);
    const highlighter = await createKtoryHighlighter(window.vscodetextmate, window.onig, grammar);
    const syncScroll = () => { output.scrollTop = input.scrollTop; output.scrollLeft = input.scrollLeft; };
    let pending = false;
    const render = () => {
      if (pending) return;
      pending = true;
      requestAnimationFrame(() => {
        pending = false;
        output.innerHTML = highlighter.highlightLines(input.value).join('\n') + '\n';
        document.dispatchEvent(new CustomEvent('ktory:source-locales', { detail: highlighter.sourceLocales(input.value) }));
        syncScroll();
      });
    };
    input.addEventListener('input', render);
    input.addEventListener('scroll', syncScroll);
    document.addEventListener('ktory:source-changed', render);
    input.parentElement.classList.add('highlight-ready');
    render();
    window.addEventListener('pagehide', () => highlighter.dispose(), { once: true });
  } catch (error) {
    // Keep the textarea readable and editable when highlighting is unavailable.
    console.warn('[Ktory] Source highlighting unavailable:', error.message);
  }
}

// The offline VS Code Webview also uses the tokenizer for toolbar locale suggestions.
if (window.ktoryReaderHost || document.getElementById('editorDrawer')?.classList.contains('open')) {
  loadHighlighting();
} else {
  document.addEventListener('ktory:editor-opened', loadHighlighting, { once: true });
}
