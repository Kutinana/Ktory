function createReaderEditor({elements: el, state, i18n, escapeHtml, startSession, hideStoryCompletion, waitForRuntime, reportError}) {
  const DRAFT_STORAGE_KEY = 'ktory_editor_draft';
  const DRAFT_SAVE_DEBOUNCE_MS = 300;
  let draftSaveTimer = null;
  let cleanSource = null;
  let copyFeedbackTimer = null;

  function localeTexts() {
    return i18n[state.uiLocale] || i18n.en;
  }

  function samplePlaceholder() {
    return localeTexts().samplePlaceholder;
  }

  function dispatchEditorEvent(name) {
    if (typeof Event === 'function' && document.dispatchEvent) {
      document.dispatchEvent(new Event(name));
    }
  }

  function readSavedDraft() {
    if (window.ktoryReaderHost) return null;
    try {
      return localStorage.getItem(DRAFT_STORAGE_KEY);
    } catch {
      return null;
    }
  }

  function persistDraft(value) {
    if (window.ktoryReaderHost) return;
    try {
      if (cleanSource !== null && value === cleanSource) {
        localStorage.removeItem(DRAFT_STORAGE_KEY);
      } else {
        localStorage.setItem(DRAFT_STORAGE_KEY, value);
      }
    } catch { }
  }

  function clearSavedDraft() {
    clearTimeout(draftSaveTimer);
    draftSaveTimer = null;
    if (window.ktoryReaderHost) return;
    try {
      localStorage.removeItem(DRAFT_STORAGE_KEY);
    } catch { }
  }

  function scheduleDraftSave() {
    if (window.ktoryReaderHost) return;
    clearTimeout(draftSaveTimer);
    draftSaveTimer = setTimeout(() => {
      draftSaveTimer = null;
      persistDraft(el.scriptInput.value);
    }, DRAFT_SAVE_DEBOUNCE_MS);
  }

  function hasUnsavedChanges() {
    return !window.ktoryReaderHost && Boolean(el.scriptInput) && cleanSource !== null && el.scriptInput.value !== cleanSource;
  }

  function handleBeforeUnload(event) {
    if (draftSaveTimer !== null) {
      clearTimeout(draftSaveTimer);
      draftSaveTimer = null;
      if (el.scriptInput) persistDraft(el.scriptInput.value);
    }
    if (hasUnsavedChanges()) {
      event.preventDefault();
      event.returnValue = '';
    }
  }

  function downloadFilename(script) {
    const titleMatch = script.match(/\/\/\s*title\s*[:：]\s*(.+)/i);
    const rawName = (titleMatch && titleMatch[1].trim()) || state.currentSampleKey || 'script';
    const cleaned = rawName.replace(/^\[[^\]]+\]\s*/, '').replace(/[\\/:*?"<>|]+/g, '-').trim();
    const base = cleaned || 'script';
    return /\.ktr$/i.test(base) ? base : `${base}.ktr`;
  }

  function downloadScript() {
    const script = el.scriptInput ? el.scriptInput.value : '';
    const blob = new Blob([script], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = downloadFilename(script);
    if (document.body?.appendChild) document.body.appendChild(link);
    link.click?.();
    link.remove?.();
    URL.revokeObjectURL(url);
    cleanSource = script;
  }

  async function copyScript() {
    const script = el.scriptInput ? el.scriptInput.value : '';
    let copied = false;
    if (typeof navigator !== 'undefined' && navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
      try {
        await navigator.clipboard.writeText(script);
        copied = true;
      } catch { }
    }
    if (!copied) {
      const temp = document.createElement('textarea');
      temp.value = script;
      temp.setAttribute?.('readonly', '');
      if (temp.style) {
        temp.style.position = 'fixed';
        temp.style.opacity = '0';
      }
      document.body?.appendChild?.(temp);
      temp.select?.();
      try {
        copied = Boolean(document.execCommand?.('copy'));
      } catch {
        copied = false;
      }
      temp.remove?.();
    }
    if (copied && el.btnCopyScript) {
      const label = el.btnCopyScript.querySelector?.('[data-i18n="copyLabel"]');
      if (label) {
        label.textContent = localeTexts().copiedLabel || 'Copied';
        clearTimeout(copyFeedbackTimer);
        copyFeedbackTimer = setTimeout(() => {
          copyFeedbackTimer = null;
          label.textContent = localeTexts().copyLabel || 'Copy script';
        }, 1500);
      }
    }
  }

  function openEditorDrawer() {
    if (el.editorDrawer.classList.contains('open')) return;
    closeAllDrawers();
    el.editorDrawer.classList.add('open');
    el.drawerBackdrop.classList.add('active');
    dispatchEditorEvent('ktory:editor-opened');
    loadSamples();
  }

  function toggleEditorDrawer() {
    if (el.editorDrawer.classList.contains('open')) {
      closeAllDrawers();
    } else {
      openEditorDrawer();
    }
  }

  function closeAllDrawers() {
    el.editorDrawer.classList.remove('open');
    el.drawerBackdrop.classList.remove('active');
  }

  function setupDrawerResizer() {
    if (!el.drawerResizer || !el.editorDrawer) return;

    // Restore saved width if valid
    try {
      const saved = localStorage.getItem('ktory_editor_drawer_width');
      if (saved) {
        const numW = parseFloat(saved);
        const minW = Math.min(480, window.innerWidth * 0.9);
        const maxW = window.innerWidth * 0.9;
        if (!isNaN(numW) && numW >= minW && numW <= maxW) {
          el.editorDrawer.style.width = `${numW}px`;
        }
      }
    } catch { }

    const onDragStart = (startClientX) => {
      el.editorDrawer.classList.add('no-transition');
      document.body.classList.add('is-resizing-drawer');

      const updateWidth = (clientX) => {
        const minW = Math.min(480, window.innerWidth * 0.9);
        const maxW = window.innerWidth * 0.9;
        let newW = clientX;
        if (newW < minW) newW = minW;
        if (newW > maxW) newW = maxW;
        el.editorDrawer.style.width = `${newW}px`;
      };

      const onMouseMove = (e) => updateWidth(e.clientX);
      const onTouchMove = (e) => {
        if (e.touches && e.touches.length > 0) {
          updateWidth(e.touches[0].clientX);
        }
      };

      const onDragEnd = () => {
        el.editorDrawer.classList.remove('no-transition');
        document.body.classList.remove('is-resizing-drawer');
        window.removeEventListener('mousemove', onMouseMove);
        window.removeEventListener('mouseup', onDragEnd);
        window.removeEventListener('touchmove', onTouchMove);
        window.removeEventListener('touchend', onDragEnd);

        try {
          localStorage.setItem('ktory_editor_drawer_width', el.editorDrawer.style.width);
        } catch { }
      };

      window.addEventListener('mousemove', onMouseMove);
      window.addEventListener('mouseup', onDragEnd);
      window.addEventListener('touchmove', onTouchMove, { passive: true });
      window.addEventListener('touchend', onDragEnd);
    };

    el.drawerResizer.addEventListener('mousedown', (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      e.stopPropagation();
      onDragStart(e.clientX);
    });

    el.drawerResizer.addEventListener('touchstart', (e) => {
      if (e.touches && e.touches.length > 0) {
        onDragStart(e.touches[0].clientX);
      }
    }, { passive: true });

    // Support dragging directly via pull handle when drawer is already open
    let handleStartX = 0;
    let isHandleDragging = false;

    el.btnToggleEditor.addEventListener('mousedown', (e) => {
      if (e.button !== 0) return;
      if (!el.editorDrawer.classList.contains('open')) return;
      handleStartX = e.clientX;
      isHandleDragging = false;

      const onHandleMouseMove = (moveEvent) => {
        if (!isHandleDragging && Math.abs(moveEvent.clientX - handleStartX) > 4) {
          isHandleDragging = true;
          el.editorDrawer.classList.add('no-transition');
          document.body.classList.add('is-resizing-drawer');
        }
        if (isHandleDragging) {
          const minW = Math.min(480, window.innerWidth * 0.9);
          const maxW = window.innerWidth * 0.9;
          let newW = moveEvent.clientX;
          if (newW < minW) newW = minW;
          if (newW > maxW) newW = maxW;
          el.editorDrawer.style.width = `${newW}px`;
        }
      };

      const onHandleMouseUp = () => {
        window.removeEventListener('mousemove', onHandleMouseMove);
        window.removeEventListener('mouseup', onHandleMouseUp);

        if (isHandleDragging) {
          el.editorDrawer.classList.remove('no-transition');
          document.body.classList.remove('is-resizing-drawer');
          try {
            localStorage.setItem('ktory_editor_drawer_width', el.editorDrawer.style.width);
          } catch { }
          setTimeout(() => { isHandleDragging = false; }, 60);
        }
      };

      window.addEventListener('mousemove', onHandleMouseMove);
      window.addEventListener('mouseup', onHandleMouseUp);
    });

    // Intercept click on btnToggleEditor if it was a drag
    el.btnToggleEditor.addEventListener('click', (e) => {
      if (isHandleDragging) {
        e.stopImmediatePropagation();
        isHandleDragging = false;
      }
    }, true);

    // Keep drawer width bounded on window resize
    window.addEventListener('resize', () => {
      const maxW = window.innerWidth * 0.9;
      const currentW = parseFloat(el.editorDrawer.style.width);
      if (!isNaN(currentW) && currentW > maxW) {
        el.editorDrawer.style.width = `${maxW}px`;
      }
    });
  }

  function setupCustomSampleSelect() {
    const wrapper = document.getElementById('sampleSelectWrapper');
    const trigger = document.getElementById('sampleSelectTrigger');
    const triggerText = document.getElementById('sampleSelectTriggerText');
    const list = document.getElementById('sampleSelectOptionsList');
    if (!wrapper || !trigger || !list) return;

    function renderOptions() {
      list.innerHTML = '';
      const options = Array.from(el.sampleSelect.options);
      const selectedVal = el.sampleSelect.value;

      let selectedText = samplePlaceholder();

      options.forEach(opt => {
        if (!opt.value) return;
        const isSelected = opt.value === selectedVal;
        if (isSelected) selectedText = opt.textContent;

        const item = document.createElement('div');
        item.className = `custom-select-option ${isSelected ? 'selected' : ''}`;
        item.setAttribute('role', 'option');
        item.setAttribute('aria-selected', isSelected ? 'true' : 'false');
        item.dataset.value = opt.value;
        item.innerHTML = `
          <span class="option-check">✓</span>
          <span class="option-title">${escapeHtml(opt.textContent)}</span>
        `;

        item.addEventListener('click', (e) => {
          e.stopPropagation();
          el.sampleSelect.value = opt.value;
          el.sampleSelect.dispatchEvent(new Event('change'));
          wrapper.classList.remove('open');
          trigger.setAttribute('aria-expanded', 'false');
          renderOptions();
        });

        list.appendChild(item);
      });

      triggerText.textContent = selectedText;
    }

    trigger.addEventListener('click', (e) => {
      e.stopPropagation();
      const isOpen = wrapper.classList.toggle('open');
      trigger.setAttribute('aria-expanded', isOpen ? 'true' : 'false');
    });

    document.addEventListener('click', (e) => {
      if (!wrapper.contains(e.target)) {
        wrapper.classList.remove('open');
        trigger.setAttribute('aria-expanded', 'false');
      }
    });

    document.addEventListener('keydown', (e) => {
      if (e.code === 'Escape' && wrapper.classList.contains('open')) {
        wrapper.classList.remove('open');
        trigger.setAttribute('aria-expanded', 'false');
      }
    });

    window.refreshCustomSampleSelect = renderOptions;
    renderOptions();
  }


  let editorLintTimer;
  let editorLintVersion = 0;

  function scheduleEditorLint() {
    clearTimeout(editorLintTimer);
    const version = ++editorLintVersion;
    editorLintTimer = setTimeout(() => lintEditorSource(version), 250);
  }

  async function lintEditorSource(version) {
    const panel = document.getElementById('editorDiagnostics');
    if (!panel || window.ktoryReaderHost) return;
    const script = el.scriptInput.value;
    try {
      let diagnostics = [];
      if (script.trim()) {
        const runtime = window.KtoryWasm || await waitForRuntime();
        diagnostics = await runtime.lintSample(script);
      }
      if (version !== editorLintVersion || script !== el.scriptInput.value) return;
      panel.hidden = diagnostics.length === 0;
      document.getElementById('editorDiagnosticSummary').textContent = ({
        zh: `剧本诊断（${diagnostics.length}）`,
        ja: `スクリプト診断（${diagnostics.length}）`
      })[state.uiLocale] || `Script diagnostics (${diagnostics.length})`;
      document.getElementById('editorDiagnosticMessages').textContent = diagnostics.map(item =>
        `L${item.line}:${item.column} · ${item.code}: ${item.message}`).join('\n');
    } catch (error) {
      if (version === editorLintVersion) {
        panel.hidden = true;
        console.error('[Ktory] Script check failed:', error);
      }
    }
  }

  async function loadSamples() {
    if (window.ktoryReaderHost) return;
    try {
      const runtime = window.KtoryWasm || await waitForRuntime();
      const samples = await runtime.getSamples();

      if (samples) {
        state.samples = samples;

        // Populate drawer dropdown
        if (el.sampleSelect) {
          const prevValue = el.sampleSelect.value;
          el.sampleSelect.innerHTML = `<option value="">${escapeHtml(samplePlaceholder())}</option>`;

          for (const name of Object.keys(state.samples)) {
            const opt = document.createElement('option');
            opt.value = name;
            opt.textContent = name;
            el.sampleSelect.appendChild(opt);
          }

          if (state.currentSampleKey && state.samples[state.currentSampleKey]) {
            el.sampleSelect.value = state.currentSampleKey;
          } else if (prevValue && state.samples[prevValue]) {
            el.sampleSelect.value = prevValue;
          }
          if (window.refreshCustomSampleSelect) window.refreshCustomSampleSelect();
        }
      }
    } catch (err) {
      console.error('Failed to load samples:', err);
    }
  }

  function syncSampleSelect(sampleKey) {
    if (el.sampleSelect && sampleKey) el.sampleSelect.value = sampleKey;
    if (window.refreshCustomSampleSelect) window.refreshCustomSampleSelect();
  }

  async function populate() {
    await loadSamples();
    const first = Object.keys(state.samples)[0];
    if (first && !state.payload && !state.currentSampleKey) {
      state.currentSampleKey = first;
      cleanSource = state.samples[first];
      const savedDraft = readSavedDraft();
      el.scriptInput.value = savedDraft !== null ? savedDraft : state.samples[first];
      dispatchEditorEvent('ktory:source-changed');
      syncSampleSelect(first);
    }
  }

  async function resetToActiveSample() {
    if (Object.keys(state.samples).length === 0) {
      await loadSamples();
    }
    const key = (state.currentSampleKey && state.samples[state.currentSampleKey])
      ? state.currentSampleKey
      : Object.keys(state.samples)[0];
    if (!key || state.samples[key] === undefined) return false;
    const sample = state.samples[key];
    state.currentSampleKey = key;
    cleanSource = sample;
    clearSavedDraft();
    el.scriptInput.value = sample;
    dispatchEditorEvent('ktory:source-changed');
    syncSampleSelect(key);
    closeAllDrawers();
    await startSession(sample);
    return true;
  }

  function bind() {
    setupDrawerResizer();
    setupCustomSampleSelect();
    if (!window.ktoryReaderHost) {
      el.scriptInput.addEventListener('input', () => {
        scheduleEditorLint();
        scheduleDraftSave();
      });
      document.addEventListener('ktory:source-changed', scheduleEditorLint);
      window.addEventListener?.('beforeunload', handleBeforeUnload);
    }
    // Drawers
    el.btnToggleEditor.addEventListener('click', (e) => {
      e.stopPropagation();
      toggleEditorDrawer();
    });

    el.btnCloseEditor.addEventListener('click', () => closeAllDrawers());
    el.drawerBackdrop.addEventListener('click', () => closeAllDrawers());

    // Drawer sample select
    el.sampleSelect.addEventListener('change', () => {
      const selected = el.sampleSelect.value;
      if (selected && state.samples[selected]) {
        if (selected !== state.currentSampleKey && state.status === 'Completed' && !window.ktoryReaderHost) {
          hideStoryCompletion();
        }
        state.currentSampleKey = selected;
        cleanSource = state.samples[selected];
        clearSavedDraft();
        el.scriptInput.value = state.samples[selected];
        dispatchEditorEvent('ktory:source-changed');
        syncSampleSelect(selected);
      }
    });

    // Upload .ktr script file
    if (el.btnUploadScript && el.fileInputKtr) {
      el.btnUploadScript.addEventListener('click', () => {
        el.fileInputKtr.value = '';
        el.fileInputKtr.click();
      });

      el.fileInputKtr.addEventListener('change', async (e) => {
        const file = e.target.files && e.target.files[0];
        if (!file) return;
        if (state.status === 'Completed' && !window.ktoryReaderHost) hideStoryCompletion();

        try {
          const content = await file.text();
          cleanSource = content;
          clearSavedDraft();
          el.scriptInput.value = content;
          dispatchEditorEvent('ktory:source-changed');

          // Extract title from comment or file name
          let title = file.name.replace(/\.(ktr|ktory|txt)$/i, '');
          const titleMatch = content.match(/\/\/\s*title\s*[:：]\s*(.+)/i);
          if (titleMatch && titleMatch[1].trim()) {
            title = titleMatch[1].trim();
          }

          // Add uploaded script to samples dictionary and select it
          const customKey = `[${localeTexts().uploadedTag}] ${title}`;
          state.samples[customKey] = content;
          state.currentSampleKey = customKey;

          if (el.sampleSelect) {
            let opt = Array.from(el.sampleSelect.options).find(o => o.value === customKey);
            if (!opt) {
              opt = document.createElement('option');
              opt.value = customKey;
              opt.textContent = customKey;
              el.sampleSelect.appendChild(opt);
            }
            el.sampleSelect.value = customKey;
            if (window.refreshCustomSampleSelect) window.refreshCustomSampleSelect();
          }

          closeAllDrawers();
          await startSession(content);
        } catch (err) {
          console.error('Failed to read uploaded script file:', err);
          const prefix = localeTexts().uploadErrorPrefix || 'Failed to read script file: ';
          const message = `${prefix}${err?.message || err}`;
          if (window.ktoryReaderHost) window.ktoryReaderHost.onError(message);
          else if (reportError) reportError(message);
        }
      });
    }

    if (el.btnDownloadScript) {
      el.btnDownloadScript.addEventListener('click', () => downloadScript());
    }

    if (el.btnCopyScript) {
      el.btnCopyScript.addEventListener('click', () => copyScript());
    }

    // Run Script from editor
    el.btnRunScript.addEventListener('click', async () => {
      const script = el.scriptInput.value;
      closeAllDrawers();
      await startSession(script);
    });
  }

  return {bind, populate, loadSamples, scheduleLint: scheduleEditorLint, lintEditorSource,
    open: openEditorDrawer, toggle: toggleEditorDrawer, close: closeAllDrawers,
    resetToActiveSample, downloadScript, copyScript, hasUnsavedChanges};
}
