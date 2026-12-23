/**
 * Ktory Archives - Minimalist Ink Pure-Text Reader Client
 * Compliant with Ktory Implementation Specification v1.0
 */

function savedLanguage(key) {
  if (window.ktoryReaderHost) return null;
  try { return localStorage.getItem(key) || null; }
  catch { return null; }
}

function saveLanguage(key, value) {
  if (window.ktoryReaderHost) return;
  try {
    if (value) localStorage.setItem(key, value);
    else localStorage.removeItem(key);
  } catch { /* Storage may be disabled. */ }
}

function interfaceLocale(tag) {
  return /^(zh|ja)/i.exec(tag || '')?.[0].toLowerCase() || 'en';
}

let state = {
  status: 'Ready',
  payload: null,
  choice: null,
  uiLocale: interfaceLocale(window.__KTORY_INITIAL_LOCALE__ || document.documentElement?.lang),
  // Preserve the user's Auto selection. A session can report the file baseline
  // even when no preference was sent and each section follows its own baseline.
  requestedLocale: savedLanguage('ktory-primary-locale'),
  secondaryLocale: savedLanguage('ktory-secondary-locale'),
  defaultLocale: null,
  autoPlay: false,

  // Typewriter & Presentation
  isTyping: false,
  inlinePlayback: null,
  fullTextHtml: '',
  currentActivePassageEl: null,
  currentActiveSpeakerEl: null,
  currentActiveTypingEl: null,
  currentActiveCursorEl: null,
  currentActiveChoiceEl: null,
  timing: null,
  countdownPhase: null,
  countdownStart: 0,
  autoPlayDeadline: null,

  // Narrative Stream Data
  currentSessionId: '',
  currentPresentationId: 0,
  beatsCount: 0,
  diagnostics: [],
  callStackDepth: 0,
  currentSampleKey: '',
  samples: {}
};
const primaryReaderState = state;
let inlineText;

// DOM Elements Cache
let el = {
  body: document.body,
  readerViewport: document.getElementById('readerViewport'),
  readerContainer: document.getElementById('readerContainer'),
  storyStream: document.getElementById('storyStream'),
  storyCompletedBanner: document.getElementById('storyCompletedBanner'),
  storyCompletedTitle: document.getElementById('storyCompletedTitle'),
  btnReplayStory: document.getElementById('btnReplayStory'),
  portraitStage: document.getElementById('portraitStage'),
  runtimeDiagnostics: document.getElementById('runtimeDiagnostics'),
  runtimeDiagnosticSummary: document.getElementById('runtimeDiagnosticSummary'),
  runtimeDiagnosticMessages: document.getElementById('runtimeDiagnosticMessages'),

  // Top Nav
  langSwitcher: document.getElementById('langSwitcher'),
  primaryLanguage: document.getElementById('primaryLanguage'),
  secondaryLanguage: document.getElementById('secondaryLanguage'),
  btnAutoPlay: document.getElementById('btnAutoPlay'),
  btnToggleEditor: document.getElementById('btnToggleEditor'),
  btnRestartSession: document.getElementById('btnRestartSession'),
  btnGoHome: document.getElementById('btnGoHome'),
  navHomeText: document.getElementById('navHomeText'),

  // Portal Landing Overlay
  portalOverlay: document.getElementById('portalOverlay'),
  btnPortalSample: document.getElementById('btnPortalSample'),
  btnPortalWrite: document.getElementById('btnPortalWrite'),
  portalTagline: document.getElementById('portalTagline'),
  portalSampleTitle: document.getElementById('portalSampleTitle'),
  portalWriteTitle: document.getElementById('portalWriteTitle'),

  // Desktop Lyrics Dock
  readerLyricsScrim: document.getElementById('readerLyricsScrim'),
  readerLyricsDock: document.getElementById('readerLyricsDock'),

  // Floating Dock
  floatingDock: document.getElementById('floatingDock'),
  dockProgressBar: document.getElementById('dockProgressBar'),
  dockStatusDot: document.getElementById('dockStatusDot'),
  dockStatusText: document.getElementById('dockStatusText'),
  dockStepHint: document.getElementById('dockStepHint'),
  dockLocaleTag: document.getElementById('dockLocaleTag'),

  // Drawers & Backdrop
  editorDrawer: document.getElementById('editorDrawer'),
  drawerBackdrop: document.getElementById('drawerBackdrop'),
  btnCloseEditor: document.getElementById('btnCloseEditor'),
  sampleSelect: document.getElementById('sampleSelect'),
  scriptInput: document.getElementById('scriptInput'),
  btnUploadScript: document.getElementById('btnUploadScript'),
  btnDownloadScript: document.getElementById('btnDownloadScript'),
  btnCopyScript: document.getElementById('btnCopyScript'),
  fileInputKtr: document.getElementById('fileInputKtr'),
  btnRunScript: document.getElementById('btnRunScript'),
  editorErrorBanner: document.getElementById('editorErrorBanner'),
  editorErrorMessage: document.getElementById('editorErrorMessage'),
  btnErrorRetry: document.getElementById('btnErrorRetry'),
  btnErrorReset: document.getElementById('btnErrorReset'),
  drawerResizer: document.getElementById('drawerResizer')
};
const primaryReaderElements = el;

// Rendering runs against one presentation at a time.
// Capture that context at callback creation, so sibling timers never read each
// other's state or accidentally target the session's legacy "current" output.
let currentPresentationLane = null;

function withPresentationContext(context, action) {
  const previous = { state, elements: el, lane: currentPresentationLane };
  state = context.state;
  el = context.elements;
  currentPresentationLane = context;
  if (context.isPassive !== undefined) state.isPassive = context.isPassive;
  try { return action(); }
  finally {
    state = previous.state;
    el = previous.elements;
    currentPresentationLane = previous.lane;
  }
}

function capturePresentationCallback(action) {
  const context = currentPresentationLane || { state, elements: el };
  const epoch = currentSessionEpoch;
  return (...args) => {
    if (epoch !== currentSessionEpoch) return;
    const result = withPresentationContext(context, () => action(...args));
    if (multiTrackReader.active) multiTrackReader.updateDock();
    return result;
  };
}

const PORTAL_I18N = (typeof window !== 'undefined' && window.__KTORY_I18N__) || {
  'zh': {
    tagline: '轻量 · 优雅 · 对白驱动的叙事创作与接入系统',
    sampleTitle: '尝试示例剧本',
    writeTitle: '撰写我的剧本',
    home: '官网',
    homeTitle: '访问 Ktory 官网',
    langSwitcherTitle: '界面语言', primaryLanguage: '主语言', automatic: '自动', secondaryLanguage: '副语言', secondaryOff: '关闭',
    autoPlayTitle: '自动阅读模式 (A)',
    restartTitle: '重新从头开始试读 (R)',
    homeUrl: 'https://ktory.ink',
    stepHint: '点击页面或按 [空格] 推进阅读 ▾',
    hintAdvance: '推进',
    continueLabel: '继续',
    hintAuto: '自动阅读',
    hintRestart: '重新开始',
    hintEditor: '编辑器',
    editorTitle: '剧本编辑器 (.ktr)',
    editorToggleTitle: '展开 / 收起编辑器 (E)',
    editorCloseTitle: '关闭 (Esc)',
    editorResizeTitle: '按住拖拽调整宽度',
    catalogLabel: '内置示例剧本',
    sourceLabel: '脚本源码 (.ktr)',
    uploadLabel: '上传剧本',
    uploadTitle: '上传本地 .ktr 文件并试读',
    downloadLabel: '下载 .ktr',
    downloadTitle: '将当前脚本下载为 .ktr 文件',
    copyLabel: '复制脚本',
    copyTitle: '复制当前脚本到剪贴板',
    copiedLabel: '已复制',
    runLabel: '重新加载并试读',
    samplePlaceholder: '选择示例剧本',
    uploadedTag: '上传',
    parseErrorPrefix: '解析错误: ',
    uploadErrorPrefix: '读取剧本文件失败: ',
    errorRetryLabel: '重试',
    errorResetLabel: '重置示例'
  },
  'en': {
    tagline: 'Lightweight, elegant, dialogue-driven narrative engine and runtime',
    sampleTitle: 'Try Sample Script',
    writeTitle: 'Write My Script',
    home: 'Home',
    homeTitle: 'Visit Ktory Homepage',
    langSwitcherTitle: 'Interface language', primaryLanguage: 'Story', automatic: 'Auto', secondaryLanguage: 'Translation', secondaryOff: 'Off',
    autoPlayTitle: 'Auto-advance mode (A)',
    restartTitle: 'Restart from beginning (R)',
    homeUrl: 'https://ktory.ink/en/',
    stepHint: 'Click screen or press [Space] to advance ▾',
    hintAdvance: 'Advance',
    continueLabel: 'Continue',
    hintAuto: 'Auto-read',
    hintRestart: 'Restart',
    hintEditor: 'Editor',
    editorTitle: 'Script Editor (.ktr)',
    editorToggleTitle: 'Toggle editor (E)',
    editorCloseTitle: 'Close (Esc)',
    editorResizeTitle: 'Drag to resize',
    catalogLabel: 'Built-in samples',
    sourceLabel: 'Script source (.ktr)',
    uploadLabel: 'Upload script',
    uploadTitle: 'Upload a local .ktr file and preview it',
    downloadLabel: 'Download .ktr',
    downloadTitle: 'Download current script as a .ktr file',
    copyLabel: 'Copy script',
    copyTitle: 'Copy current script to clipboard',
    copiedLabel: 'Copied',
    runLabel: 'Reload & preview',
    samplePlaceholder: 'Choose a sample',
    uploadedTag: 'Uploaded',
    parseErrorPrefix: 'Parse error: ',
    uploadErrorPrefix: 'Failed to read script file: ',
    errorRetryLabel: 'Retry',
    errorResetLabel: 'Reset sample'
  },
  'ja': {
    tagline: '軽量・優雅・対話主導のシナリオ制作・接続システム',
    sampleTitle: 'サンプルを試読',
    writeTitle: '脚本を作成する',
    home: '公式サイト',
    homeTitle: 'Ktory 公式サイトへ',
    langSwitcherTitle: '表示言語', primaryLanguage: '主言語', automatic: '自動', secondaryLanguage: '副言語', secondaryOff: 'オフ',
    autoPlayTitle: '自動進行モード (A)',
    restartTitle: '最初からやり直す (R)',
    homeUrl: 'https://ktory.ink/ja/',
    stepHint: '画面クリックまたは [Space] で進行 ▾',
    hintAdvance: '進行',
    continueLabel: '進む',
    hintAuto: '自動進行',
    hintRestart: '最初から',
    hintEditor: 'エディタ',
    editorTitle: 'スクリプトエディタ (.ktr)',
    editorToggleTitle: 'エディタを開く / 閉じる (E)',
    editorCloseTitle: '閉じる (Esc)',
    editorResizeTitle: 'ドラッグで幅を変更',
    catalogLabel: '内蔵サンプル',
    sourceLabel: 'スクリプトソース (.ktr)',
    uploadLabel: 'スクリプトを読み込む',
    uploadTitle: 'ローカルの .ktr ファイルを読み込んで試読',
    downloadLabel: '.ktr を保存',
    downloadTitle: '現在のスクリプトを .ktr ファイルとして保存',
    copyLabel: 'スクリプトをコピー',
    copyTitle: '現在のスクリプトをクリップボードにコピー',
    copiedLabel: 'コピーしました',
    runLabel: '再読み込みして試読',
    samplePlaceholder: 'サンプルを選択',
    uploadedTag: 'アップロード',
    parseErrorPrefix: '構文エラー: ',
    uploadErrorPrefix: 'スクリプトファイルの読み込みに失敗しました: ',
    errorRetryLabel: '再試行',
    errorResetLabel: 'サンプルに戻す'
  }
};

function updatePortalLabels(locale) {
  if (!window.ktoryReaderHost) updateStoryCompletionLabels(locale);
  const texts = PORTAL_I18N[locale] || PORTAL_I18N['en'];
  if (el.portalTagline) el.portalTagline.textContent = texts.tagline;
  if (el.portalSampleTitle) el.portalSampleTitle.textContent = texts.sampleTitle;
  if (el.portalWriteTitle) el.portalWriteTitle.textContent = texts.writeTitle;
  if (el.navHomeText) el.navHomeText.textContent = texts.home;
  if (el.btnGoHome) {
    el.btnGoHome.href = texts.homeUrl;
    el.btnGoHome.title = texts.homeTitle;
  }
  if (el.langSwitcher) {
    el.langSwitcher.title = texts.langSwitcherTitle;
    el.langSwitcher.setAttribute('aria-label', texts.langSwitcherTitle);
    el.langSwitcher.querySelectorAll('.pill-btn').forEach(btn => {
      const selected = btn.dataset.locale === locale;
      btn.classList.toggle('active', selected);
      btn.setAttribute('aria-pressed', String(selected));
    });
  }
  if (el.btnAutoPlay) el.btnAutoPlay.title = texts.autoPlayTitle;
  if (el.btnRestartSession) el.btnRestartSession.title = texts.restartTitle;
  if (el.dockStatusText && state.status === 'Ready') el.dockStatusText.textContent = statusLabel('Ready', locale);
  if (el.dockStepHint && state.status === 'Ready') el.dockStepHint.textContent = texts.stepHint || 'Click screen or press [Space] to advance ▾';
  document.querySelectorAll('[data-i18n]').forEach(node => {
    const value = texts[node.dataset.i18n];
    if (value) node.textContent = value;
  });
  document.querySelectorAll('[data-i18n-title]').forEach(node => {
    const value = texts[node.dataset.i18nTitle];
    if (value) node.title = value;
  });
  if (window.refreshCustomSampleSelect) window.refreshCustomSampleSelect();
}

let readerStage;
const stageIssues = new Set();
function reportStageIssue(level, code, message, line) {
  const detail = [line ? `L${line}` : '', code, message].filter(Boolean).join(' · ');
  stageIssues.add(detail);
  console[level === 'error' ? 'error' : 'warn']('[Ktory]', detail);
  renderDiagnostics();
}

const readerEditor = createReaderEditor({
  elements: primaryReaderElements, state: primaryReaderState, i18n: PORTAL_I18N,
  escapeHtml, startSession, hideStoryCompletion, waitForRuntime, reportError: reportSessionError
});

function hidePortal() {
  if (el.portalOverlay) {
    el.portalOverlay.classList.add('portal-hidden');
  }
}

function showPortal() {
  if (window.ktoryReaderHost) return;
  if (el.portalOverlay) {
    el.portalOverlay.classList.remove('portal-hidden');
  }
}

// ==========================================================================
// Initialization
// ==========================================================================
document.addEventListener('DOMContentLoaded', async () => {
  inlineText = await import(window.__ktoryReaderAssetUrl('inline-text.mjs'));
  if (!window.ktoryReaderHost) {
    try {
      const {createReaderStage} = await import(window.__ktoryReaderAssetUrl('reader-stage.js'));
      readerStage = await createReaderStage(document.getElementById('app'), document.getElementById('readerDialogue'), reportStageIssue);
    } catch (error) {
      reportStageIssue('error', 'stage.init', error.message);
    }
  }
  setupEventListeners();

  updatePortalLabels(state.uiLocale);
  updateLanguageOptions();

  if (window.ktoryReaderHost) {
    hidePortal();
    window.ktoryReaderHost.onDomReady();
    return;
  }
  await readerEditor.populate();
});

function setupEventListeners() {
  readerEditor.bind();
  // Resume any pending audio on first user gesture
  ['click', 'keydown', 'pointerdown', 'touchstart'].forEach(evt => {
    window.addEventListener(evt, () => readerStage?.unlock(), { passive: true });
  });

  // Viewport / Reading area click
  el.readerViewport.addEventListener('click', (e) => {
    // Prevent advance if clicking on choices, drawers, top nav, or buttons
    if (
      e.target.closest('.choice-group-block') ||
      e.target.closest('.drawer') ||
      e.target.closest('.top-nav') ||
      e.target.closest('.floating-dock') ||
      e.target.closest('.completion-replay-btn')
    ) {
      return;
    }
    handleAdvanceAction();
  });
  const app = document.getElementById('app');
  const dialogue = document.getElementById('readerDialogue');
  app?.addEventListener('click', event => {
    if (dialogue?.inert && event.target === app) handleAdvanceAction();
  });

  // Spacebar and Enter to advance
  window.addEventListener('keydown', (e) => {
    if (e.target.tagName === 'TEXTAREA' || e.target.tagName === 'INPUT' || e.target.tagName === 'SELECT') {
      return;
    }
    // Escape must work even while a button (e.g. the drawer handle) holds focus.
    if (e.code === 'Escape') {
      if (!document.querySelector('#sampleSelectWrapper.open')) readerEditor.close();
      return;
    }
    if (e.target.closest('button, a, [role="button"]')) return;

    if (e.code === 'Space' || e.code === 'Enter') {
      e.preventDefault();
      handleAdvanceAction();
    } else if (e.code === 'KeyF') {
      fastForwardTypewriter();
    } else if (e.code === 'KeyA') {
      toggleAutoPlay();
    } else if (e.code === 'KeyE') {
      readerEditor.toggle();
    } else if (e.code === 'KeyR') {
      restartSession();
    } else if (multiTrackReader.active) {
      multiTrackReader.chooseNumber(Number(e.key));
    } else if (state.status === 'AwaitingChoice' && state.choice) {
      // Numerical hotkeys for choices: 1, 2, 3...
      const num = parseInt(e.key, 10);
      if (!isNaN(num) && num >= 1 && num <= state.choice.options.length) {
        const option = state.choice.options[num - 1];
        if (option && option.canSelect) {
          submitChoice(option.id, state.currentPresentationId, state.currentSessionId);
        }
      }
    }
  });

  // Portal actions
  if (el.btnPortalSample) {
    el.btnPortalSample.addEventListener('click', async (e) => {
      e.stopPropagation();
      readerStage?.unlock();
      hidePortal();
      if (Object.keys(state.samples).length === 0) {
        await readerEditor.loadSamples();
      }
      const sampleKey = state.currentSampleKey || Object.keys(state.samples)[0];
      const script = (sampleKey && state.samples[sampleKey]) || el.scriptInput.value;
      if (script) {
        await startSession(script);
      }
    });
  }

  if (el.btnPortalWrite) {
    el.btnPortalWrite.addEventListener('click', (e) => {
      e.stopPropagation();
      readerStage?.unlock();
      hidePortal();
      readerEditor.toggle();
      if (el.scriptInput) {
        el.scriptInput.focus();
      }
    });
  }

  const brandEl = document.querySelector('.top-nav .brand');
  if (brandEl) {
    brandEl.addEventListener('click', () => {
      showPortal();
    });
  }

  // Language buttons
  el.primaryLanguage.addEventListener('change', e => changeLanguage(e.target.value || null));
  el.primaryLanguage.addEventListener('click', e => e.stopPropagation());
  el.secondaryLanguage?.addEventListener('change', e => changeSecondaryLanguage(e.target.value || null));
  el.secondaryLanguage?.addEventListener('click', e => e.stopPropagation());
  el.langSwitcher.querySelectorAll('.pill-btn').forEach(btn => {
    btn.addEventListener('click', e => {
      e.stopPropagation();
      changeInterfaceLanguage(btn.dataset.locale);
    });
  });

  // Auto-play toggle
  el.btnAutoPlay.addEventListener('click', (e) => {
    e.stopPropagation();
    toggleAutoPlay();
  });

  // Restart Button
  el.btnRestartSession.addEventListener('click', (e) => {
    e.stopPropagation();
    restartSession();
  });

  el.btnReplayStory.addEventListener('click', event => {
    event.stopPropagation();
    if (state.status === 'Completed' && !el.storyCompletedBanner.hidden) return restartSession();
  });

  if (el.btnErrorRetry) {
    el.btnErrorRetry.addEventListener('click', async event => {
      event.stopPropagation();
      readerEditor.close();
      await restartSession();
    });
  }

  if (el.btnErrorReset) {
    el.btnErrorReset.addEventListener('click', async event => {
      event.stopPropagation();
      clearInlineError();
      await readerEditor.resetToActiveSample();
    });
  }


}

function toggleAutoPlay() {
  if (state === primaryReaderState && multiTrackReader.active) {
    multiTrackReader.toggleAutoPlay();
    return;
  }
  state.autoPlay = !state.autoPlay;
  el.btnAutoPlay.classList.toggle('active', state.autoPlay);
  el.btnAutoPlay.setAttribute('aria-pressed', String(state.autoPlay));
  updateTimingHint();
  readerClocks.schedule();
}

// ==========================================================================
// Rust WASM initialization
// ==========================================================================
if (typeof window !== 'undefined') {
  const scriptUrl = document.currentScript?.src || document.baseURI;
  window.__ktoryReaderAssetUrl = path => new URL(path, scriptUrl).href;
  window.__ktoryWasmPromise = new Promise((resolve, reject) => {
    window.__resolveKtoryWasm = api => {
      window.KtoryWasm = api;
      resolve(api);
      onRuntimeReady();
    };
    window.__rejectKtoryWasm = error => {
      reject(error);
    };
  });
  // Actual callers may start waiting after boot has already failed.
  window.__ktoryWasmPromise.catch(() => {});
}

async function waitForRuntime() {
  let timer;
  try {
    return await Promise.race([
      window.__ktoryWasmPromise,
      new Promise((_, reject) => { timer = setTimeout(() => reject(new Error('WASM boot timeout')), 5000); })
    ]);
  } finally {
    clearTimeout(timer);
  }
}

function onRuntimeReady() {
  console.log('[Ktory] WebAssembly in-browser engine is ready.');

  if (window.ktoryReaderHost) {
    window.ktoryReaderHost.onRuntimeReady();
    return;
  }
  readerEditor.scheduleLint();
  if (Object.keys(state.samples).length === 0) readerEditor.populate();
}

// ==========================================================================
// Reader session commands
// ==========================================================================
// ==========================================================================
// Serial Session Operation Queue & Epoch Isolation
// Guarantees:
// 1. Advance, choice submission, and language switching are processed serially.
// 2. Restarting / reloading creates a new epoch; responses from old sessions are dropped.
// 3. PresentationId uniquely stamps presentations and prevents stale actions.
// ==========================================================================
let currentSessionEpoch = 0;
let sessionOpChain = Promise.resolve();
let sessionOpsSinceYield = 0;

function enqueueSessionOp(opFn) {
  const opEpoch = currentSessionEpoch;
  sessionOpChain = sessionOpChain.then(async () => {
    // If epoch changed before this op began, discard it immediately
    if (opEpoch !== currentSessionEpoch) {
      return;
    }
    // WASM calls may settle in one microtask chain. Yield periodically so a
    // zero-duration automatic lane cannot monopolize rendering or sibling input.
    if (++sessionOpsSinceYield > 32) {
      sessionOpsSinceYield = 0;
      await new Promise(resolve => setTimeout(resolve, 0));
      if (opEpoch !== currentSessionEpoch) return;
    }
    try {
      await opFn(opEpoch);
    } catch (err) {
      console.error('Session operation failed:', err);
    }
  });
  return sessionOpChain;
}

async function startSession(script, requestedLocale = state.requestedLocale, entryBlock = null) {
  hidePortal();
  clearInlineError();
  resetStoryStream();
  state.status = 'Loading';
  state.payload = null;
  state.choice = null;
  state.currentSessionId = '';
  state.currentPresentationId = 0;
  state.diagnostics = [];
  renderDiagnostics();
  state.currentActiveChoiceEl = null;
  state.requestedLocale = requestedLocale;
  selectStoryLanguage(el.primaryLanguage, requestedLocale);
  const secondaryLocale = state.secondaryLocale;
  const project = window.ktoryReaderHost?.projectSource?.();
  currentSessionEpoch++;
  const sessionEpoch = currentSessionEpoch;

  // If entryBlock is not provided or empty, normalize to null (defaults to root block)
  if (!entryBlock) {
    entryBlock = null;
  }

  return enqueueSessionOp(async (opEpoch) => {
    if (sessionEpoch !== currentSessionEpoch) return;

    try {
      const runtime = window.KtoryWasm || await waitForRuntime();

      const data = project
        ? await runtime.startProject(project.files, project.entryPath, requestedLocale, entryBlock, secondaryLocale)
        : await runtime.start(script, requestedLocale, entryBlock, secondaryLocale);
      if (sessionEpoch !== currentSessionEpoch) return;
      if (data) {
        updateState(data);
      }
    } catch (err) {
      if (sessionEpoch !== currentSessionEpoch) return;
      console.error('Failed to start session:', err);
      const prefix = (PORTAL_I18N[primaryReaderState.uiLocale] || PORTAL_I18N.en).parseErrorPrefix || 'Parse error: ';
      reportSessionError(`${prefix}${err.message || err}`);
    }
  });
}

function queuePresentationAction(method, typingOnly = false) {
  const owner = state;
  const { currentSessionId: sessionId, currentPresentationId: presentationId } = owner;
  if (!sessionId || !presentationId) return;
  const isCurrent = () => owner.currentSessionId === sessionId && owner.currentPresentationId === presentationId;
  return enqueueSessionOp(async epoch => {
    if (!isCurrent()) return;
    try {
      const runtime = window.KtoryWasm || await waitForRuntime();
      if (!runtime[method]) return;
      if (runtime.tick && readerClocks.sessionId === sessionId) await readerClocks.runTick(runtime, sessionId, epoch);
      if (epoch !== currentSessionEpoch || !isCurrent() || (typingOnly && !owner.isTyping)) return;
      const data = await runtime[method](presentationId, sessionId);
      if (epoch === currentSessionEpoch && data) updateState(data, 'clock');
    } catch (err) {
      if (epoch === currentSessionEpoch) reportSessionError(err.message || String(err));
    }
  });
}

async function submitChoice(choiceId, expectedPresentationId = null, expectedSessionId = null) {
  const token = {
    sessionId: expectedSessionId ?? state.currentSessionId,
    presentationId: expectedPresentationId ?? state.currentPresentationId
  };
  const lane = multiTrackReader.active ? multiTrackReader.findToken(token) : null;
  if (multiTrackReader.active && (!lane?.isMain || lane.state.executionEnded)) return;
  const owner = lane?.state || state;
  const isCurrent = () => owner.status === 'AwaitingChoice' && owner.currentSessionId === token.sessionId &&
    owner.currentPresentationId === token.presentationId;
  if (!isCurrent()) return;
  owner.currentActiveChoiceEl?.classList.add('has-selection');
  owner.currentActiveChoiceEl?.querySelectorAll('.choice-card-btn').forEach(button => button.disabled = true);
  owner.currentActiveChoiceEl = null;

  return enqueueSessionOp(async epoch => {
    if (!isCurrent()) return;
    try {
      const runtime = window.KtoryWasm || await waitForRuntime();
      if (runtime.tick && readerClocks.sessionId === token.sessionId) await readerClocks.runTick(runtime, token.sessionId, epoch);
      if (epoch !== currentSessionEpoch || !isCurrent()) return;
      const data = await runtime.choice(choiceId, token.presentationId, token.sessionId);
      if (epoch === currentSessionEpoch && data) updateState(data);
    } catch (err) {
      if (epoch === currentSessionEpoch) reportSessionError(err.message || String(err));
    }
  });
}

// The shared tokenizer ignores comments and literal text. These are suggestions
// only. The runtime resolves the requested language for each source section.
function updateLanguageOptions(sourceLocales = []) {
  const names = new Map([['zh', '中文'], ['en', 'English'], ['ja', '日本語']]);
  const locales = new Set(names.keys());
  for (const locale of [...sourceLocales, state.requestedLocale, state.secondaryLocale]) {
    if (locale) locales.add(locale.replaceAll('_', '-'));
  }
  for (const [select, selected] of [[el.primaryLanguage, state.requestedLocale],
                                    [el.secondaryLanguage, state.secondaryLocale]]) {
    const choices = Array.from(locales, locale => new Option(names.get(locale) || locale, locale));
    select.replaceChildren(select.options[0], ...choices);
    select.value = selected || '';
  }
}
document.addEventListener('ktory:source-locales', event => updateLanguageOptions(event.detail));

function selectStoryLanguage(select, locale) {
  select.value = locale || '';
  if (locale && !select.value) select.add(new Option(locale, locale, false, true));
}

function changeInterfaceLanguage(tag) {
  const locale = state.uiLocale = interfaceLocale(tag);
  saveLanguage('ktory-locale', locale);
  document.documentElement.lang = locale === 'zh' ? 'zh-CN' : locale;
  updatePortalLabels(locale);
  renderDiagnostics();
  if (state.status === 'Ready') return;
  updateDockStatus(state.status);
  const refresh = () => {
    if (state.currentActiveSpeakerEl) {
      state.currentActiveSpeakerEl.title = getSpeakerLanguageTitle(state.payload?.speakerActualLanguage);
    }
    if (state.status === 'WaitingForClock' && state.clockGate) {
      el.dockStepHint.textContent = readerClocks.waitHint(state.clockGate, locale);
    } else if (state.currentActiveChoiceEl && state.choice) {
      updateChoiceLabels(state.choice);
    } else {
      updateTimingHint();
    }
  };
  if (multiTrackReader.active) {
    for (const lane of multiTrackReader.lanes.values()) {
      lane.advance.textContent = PORTAL_I18N[locale].continueLabel;
      withPresentationContext(lane, refresh);
    }
    multiTrackReader.updateDock();
  } else refresh();
}

async function changeLanguage(locale) {
  state.requestedLocale = locale || null;
  saveLanguage('ktory-primary-locale', state.requestedLocale);
  selectStoryLanguage(el.primaryLanguage, state.requestedLocale);
  if (state.status === 'Error' || state.status === 'Ready') return;

  return enqueueSessionOp(async (opEpoch) => {
    if (opEpoch !== currentSessionEpoch || !state.currentSessionId) return;
    const targetSessionId = state.currentSessionId;

    try {
      const runtime = window.KtoryWasm || await waitForRuntime();

      if (runtime.tick && readerClocks.sessionId === targetSessionId) await readerClocks.runTick(runtime, targetSessionId, opEpoch);
      if (opEpoch !== currentSessionEpoch) return;
      const data = await runtime.setLanguage(locale || null, state.currentPresentationId, targetSessionId);
      if (opEpoch !== currentSessionEpoch) return;
      if (data) {
        updateState(data, true);
      }
    } catch (err) {
      if (opEpoch !== currentSessionEpoch) return;
      console.error('Failed to change language:', err);
      reportSessionError(err.message || String(err));
    }
  });
}

async function changeSecondaryLanguage(locale) {
  state.secondaryLocale = locale || null;
  saveLanguage('ktory-secondary-locale', state.secondaryLocale);
  selectStoryLanguage(el.secondaryLanguage, state.secondaryLocale);
  if (state.status === 'Error' || state.status === 'Ready') return;

  return enqueueSessionOp(async (opEpoch) => {
    if (opEpoch !== currentSessionEpoch || !state.currentSessionId) return;
    // Language settings apply to the active presentation after earlier queued inputs.
    const token = { presentationId: state.currentPresentationId, sessionId: state.currentSessionId };
    try {
      const runtime = window.KtoryWasm || await waitForRuntime();
      const data = await runtime.setSecondaryLanguage(locale || null, token.presentationId, token.sessionId);
      if (opEpoch !== currentSessionEpoch) return;
      if (data) updateState(data, 'secondary');
    } catch (err) {
      if (opEpoch !== currentSessionEpoch) return;
      console.error('Failed to change secondary language:', err);
      reportSessionError(err.message || String(err));
    }
  });
}

async function restartSession() {
  const script = (el.scriptInput && el.scriptInput.value) || (state.samples[state.currentSampleKey] || '');
  if (script) {
    await startSession(script);
  }
}

// ==========================================================================
// Narrative Stream & State Management
// ==========================================================================
function clearStoryStream() {
  retireCurrentSentence();
  multiTrackReader.reset();
  el.storyStream.innerHTML = '';
  state.beatsCount = 0;
  state.currentActiveChoiceEl = null;
}

function resetStoryStream() {
  hideStoryCompletion();
  clearStoryStream();
  readerClocks.reset();
  readerStage?.reset();
  stageIssues.clear();
}

const STORY_COMPLETION_DELAY_MS = 400;
const STORY_END_TITLES = { zh: '演出结束', en: 'The End', ja: '終演' };
let storyCompletionTimer = null;
let waitingForStoryDisplays = false;

function updateStoryCompletionLabels(locale) {
  const language = interfaceLocale(locale);
  el.storyCompletedTitle.textContent = STORY_END_TITLES[language];
  el.btnReplayStory.textContent = `↺ ${PORTAL_I18N[language].hintRestart}`;
}

function hideStoryCompletion() {
  waitingForStoryDisplays = false;
  clearTimeout(storyCompletionTimer);
  storyCompletionTimer = null;
  el.storyCompletedBanner.hidden = true;
  el.readerViewport.classList.remove('story-ended');
}

function tryShowStoryCompletion() {
  if (!waitingForStoryDisplays || primaryReaderState.status !== 'Completed') return;
  if (!readerClocks.hasPendingDisplayLifetime) showStoryCompletion();
}

function showStoryCompletion() {
  waitingForStoryDisplays = false;
  clearStoryStream();
  readerStage?.reset(1.5);
  updateStoryCompletionLabels(primaryReaderState.uiLocale);
  el.readerViewport.classList.add('story-ended');
  storyCompletionTimer = setTimeout(() => {
    storyCompletionTimer = null;
    el.storyCompletedBanner.hidden = false;
  }, STORY_COMPLETION_DELAY_MS);
}

function sanitizeRichHtml(html) {
  const sanitize = window.ktoryReaderHost?.sanitizeHtml || inlineText?.sanitizeHtml;
  return sanitize ? sanitize(html) : html;
}

function renderTextValue(value, fallback = '', plain = false) {
  return inlineText.inlinePresentation(value, fallback, !plain).html;
}

function prepareReaderPayload(payload) {
  if (!payload) return payload;
  if (payload.stepType === 1 || payload.stepType === 'Directive') return payload;
  const presentation = inlineText.inlinePresentation(payload.text?.primary, payload.content, true);
  return {
    ...payload, content: sanitizeRichHtml(presentation.html),
    actualLanguage: payload.text?.primary?.actualLanguage ?? payload.actualLanguage,
    inlinePresentation: presentation,
    speaker: payload.speakerName?.primary?.content ?? payload.speaker,
    speakerActualLanguage: payload.speakerName?.primary?.actualLanguage ?? payload.speakerActualLanguage
  };
}

function hasPrintingContent(payload) {
  return Boolean(payload?.content || payload?.inlinePresentation?.waitSeconds);
}

function renderSpeakerName(element, value, fallback = '') {
  if (value?.segments) element.innerHTML = renderTextValue(value, fallback, true);
  else element.textContent = value?.content ?? fallback;
}

function updateState(serverState, isLanguageSwitch = false) {
  // Finish or hide an outgoing display before a new output replaces its token.
  // A zero-length lifetime can also target an output first delivered by this turn.
  const newEvents = (serverState.presentationEvents || []).filter(event => !applyPresentationEvent(event));
  readerStage?.receive(serverState, isLanguageSwitch);
  readerClocks.sync(serverState);
  renderState(serverState, isLanguageSwitch);
  for (const event of newEvents) applyPresentationEvent(event);
  tryShowStoryCompletion();
}

function renderState(serverState, isLanguageSwitch) {
  window.ktoryReaderHost?.onState?.(serverState);
  const wasCompleted = state.status === 'Completed';
  const sameCompletedSession = wasCompleted && state.currentSessionId === (serverState.sessionId || '');
  const samePresentation = state.currentSessionId === serverState.sessionId &&
    state.currentPresentationId === serverState.presentationId && state.status === serverState.status;
  serverState = Object.create(serverState, {
    payload: { value: prepareReaderPayload(serverState.payload), enumerable: true }
  });
  state.status = serverState.status;
  state.payload = serverState.payload;
  state.choice = serverState.choice;
  state.currentSessionId = serverState.sessionId || '';
  state.currentPresentationId = serverState.presentationId ??
    serverState.payload?.presentationId ??
    serverState.choice?.presentationId ??
    0;
  state.timing = serverState.timing || null;
  state.secondaryLocale = serverState.secondaryLanguage || null;
  if (el.secondaryLanguage.value !== (state.secondaryLocale || '')) selectStoryLanguage(el.secondaryLanguage, state.secondaryLocale);
  state.defaultLocale = serverState.defaultLanguage;
  state.callStackDepth = serverState.callStackDepth || 0;
  state.diagnostics = serverState.diagnostics || [];
  renderDiagnostics();
  if (state.status === 'Error' || (wasCompleted && state.status !== 'Completed')) {
    hideStoryCompletion();
  }
  if (!window.ktoryReaderHost && state.status === 'Completed') {
    if (!sameCompletedSession) {
      hideStoryCompletion();
      waitingForStoryDisplays = true;
    }
    if (waitingForStoryDisplays) {
      if (!multiTrackReader.sync(serverState, isLanguageSwitch)) {
        if (sameCompletedSession && isLanguageSwitch && state.currentActiveTypingEl && hasPrintingContent(state.payload)) {
          if (isLanguageSwitch === 'secondary') renderSecondaryText(state.payload);
          else if (isLanguageSwitch === true) renderBeat(state.payload, true);
        }
      }
    }
    updateDockStatus(state.status);
    el.dockStepHint.textContent = statusLabel(state.status, primaryReaderState.uiLocale);
    return;
  }
  if (multiTrackReader.sync(serverState, isLanguageSwitch)) return;

  if (el.dockLocaleTag) {
    const act = serverState.payload?.actualLanguage;
    el.dockLocaleTag.textContent = act ? act.toUpperCase() : 'RAW';
  }

  updateDockStatus(state.status);
  if (isLanguageSwitch === 'clock' && samePresentation) {
    updateTimingHint();
    return;
  }
  if (!samePresentation) isLanguageSwitch = false;

  // Supplementary text has no presentation lifecycle. In particular, preserve the
  // running primary typewriter, its timers, and the existing choice button listeners.
  if (isLanguageSwitch === 'secondary') {
    if (state.status === 'AwaitingChoice') refreshSecondaryChoices(state.choice);
    else if (state.status === 'SuspendedAtBeat') renderSecondaryText(state.payload);
    updateTimingHint();
    return;
  }

  // The embedded preview retains its final displays.
  if (state.status === 'Completed') {
    el.storyCompletedBanner.hidden = false;
    el.dockStepHint.textContent = primaryReaderState.uiLocale === 'en'
      ? 'Story sequence concluded'
      : primaryReaderState.uiLocale === 'ja'
        ? 'シナリオの再生が終了しました'
        : '剧本演练已全部结束';
    scrollToBottom();
    return;
  }

  // If Choice Active
  if (state.status === 'AwaitingChoice' && state.choice) {
    renderChoices(state.choice);
    return;
  }

  // If Beat Active
  if (state.status === 'SuspendedAtBeat' && state.payload) {
    renderBeat(state.payload, isLanguageSwitch);
    updateTimingHint();
    return;
  }

  // If Clock Waiting
  if (state.status === 'WaitingForClock') {
    const gate = serverState.pendingClockGates?.[0];
    state.requiresInput = false;
    state.clockGate = gate || null;
    if (el.dockStepHint && gate) {
      el.dockStepHint.textContent = readerClocks.waitHint(gate, primaryReaderState.uiLocale);
    }
  }
}

function renderDiagnostics() {
  if (!el.runtimeDiagnostics) return;
  // InputIgnored (512) is a background diagnostic, never a player-facing warning.
  const warnings = state.diagnostics.filter(item => item.kind === 'Warning' || item.kind === 256);
  const total = warnings.length + stageIssues.size;
  el.runtimeDiagnostics.hidden = total === 0;
  el.runtimeDiagnosticSummary.textContent = primaryReaderState.uiLocale === 'en'
    ? `Script Warnings (${total})`
    : primaryReaderState.uiLocale === 'ja'
      ? `スクリプト警告（${total}）`
      : `剧本警告（${total}）`;
  el.runtimeDiagnosticMessages.textContent = [
    ...warnings.map(item => `${item.block || 'Root'} · L${item.lineNumber}: ${item.message}`),
    ...stageIssues
  ].join('\n');
}

function retireCurrentSentence() {
  clearTimers();
  const passage = state.currentActivePassageEl;
  if (passage) {
    passage.classList.remove('lyrics-active');
    passage.classList.add('sentence-history');
    if (currentPresentationLane?.isPassive || state.isPassive) {
      passage.hidden = true;
      passage.remove();
      if (currentPresentationLane) currentPresentationLane.panel.hidden = true;
    }
  }
  if (state.currentActiveCursorEl) state.currentActiveCursorEl.style.display = 'none';
  state.currentActivePassageEl = null;
  state.currentActiveTypingEl = null;
  state.currentActiveSpeakerEl = null;
  state.currentActiveCursorEl = null;
  state.fullTextHtml = '';
}

function renderBeat(payload, isLanguageSwitch = false) {
  const isDirective = payload.stepType === 1 || payload.stepType === 'Directive';

  if (!isLanguageSwitch) retireCurrentSentence();

  // 1. Directives beat (#do, .bg, .sfx, etc.)
  if (isDirective) {
    if (isLanguageSwitch) return;
    state.beatsCount++;
    renderDirectiveBeat(payload);
    return;
  }

  // Hot language switch: update current typing/active text and speaker if applicable
  if (isLanguageSwitch && state.currentActiveTypingEl) {
    if (state.currentActiveSpeakerEl) {
      renderSpeakerName(state.currentActiveSpeakerEl, payload.speakerName?.primary, payload.speaker || '');
      state.currentActiveSpeakerEl.title = getSpeakerLanguageTitle(payload.speakerActualLanguage);
      state.currentActiveSpeakerEl.lang = payload.speakerActualLanguage || '';
    } else if (payload.speaker && state.currentActivePassageEl) {
      const spEl = state.currentActivePassageEl.querySelector('.speaker-name');
      if (spEl) {
        renderSpeakerName(spEl, payload.speakerName?.primary, payload.speaker);
        spEl.title = getSpeakerLanguageTitle(payload.speakerActualLanguage);
        spEl.lang = payload.speakerActualLanguage || '';
      }
    }

    state.currentActiveTypingEl.lang = payload.actualLanguage || '';
    state.fullTextHtml = payload.content;
    revealText();
    renderSecondaryText(payload);
    return;
  }

  if (!hasPrintingContent(payload)) {
    if (!isLanguageSwitch) queuePresentationAction('printed');
    return;
  }
  state.beatsCount++;

  // 2. Standard Prose / Dialogue Beat
  const passage = document.createElement('div');
  passage.className = 'passage-item';

  let textContainer = null;
  let cursorEl = null;

  if (payload.speaker) {
    // Character Dialogue
    passage.classList.add('passage-dialogue');
    passage.innerHTML = `
      <div class="speaker-header">
        <span class="speaker-mark">✦</span>
        <span class="speaker-name">${renderTextValue(payload.speakerName?.primary, payload.speaker, true)}</span>
      </div>
      <div class="dialogue-body">
        <div class="dialogue-text"></div>
        <span class="typing-cursor">▎</span>
      </div>
    `;
    textContainer = passage.querySelector('.dialogue-text');
    cursorEl = passage.querySelector('.typing-cursor');
    state.currentActiveSpeakerEl = passage.querySelector('.speaker-name');
    if (state.currentActiveSpeakerEl) {
      state.currentActiveSpeakerEl.title = getSpeakerLanguageTitle(payload.speakerActualLanguage);
      state.currentActiveSpeakerEl.lang = payload.speakerActualLanguage || '';
    }
  } else {
    // Narrator
    passage.classList.add('passage-narrator');
    passage.innerHTML = `
      <p class="passage-prose"></p>
      <span class="typing-cursor">▎</span>
    `;
    textContainer = passage.querySelector('.passage-prose');
    cursorEl = passage.querySelector('.typing-cursor');
    state.currentActiveSpeakerEl = null;
  }

  textContainer.lang = payload.actualLanguage || '';
  const isPassiveLyrics = Boolean(currentPresentationLane?.isPassive || state.isPassive);
  if (isPassiveLyrics) {
    passage.classList.add('lyrics-passage-item', 'lyrics-active');
  }

  state.currentActivePassageEl = passage;
  if (currentPresentationLane) currentPresentationLane.panel.hidden = false;
  el.storyStream.appendChild(passage);
  renderSecondaryText(payload);
  scrollToBottom();

  if (isPassiveLyrics || isLanguageSwitch) {
    state.fullTextHtml = payload.content;
    state.currentActiveTypingEl = textContainer;
    state.currentActiveCursorEl = cursorEl;
    revealText();
    if (!isLanguageSwitch) queuePresentationAction('printed');
  } else {
    startTypewriter(textContainer, cursorEl, payload.content, payload.inlinePresentation);
  }
}

function renderSecondaryText(payload) {
  const passage = state.currentActivePassageEl;
  // Empty anchors have no current sentence to translate.
  if (!passage || !hasPrintingContent(payload) || payload.stepType === 1 || payload.stepType === 'Directive') return;
  const text = payload.text?.secondary;
  const speaker = payload.speakerName?.secondary;
  let block = passage.querySelector('.secondary-translation');
  if (!block && !text && !speaker) return;
  if (!block) {
    block = document.createElement('div');
    block.className = 'secondary-translation';
    block.innerHTML = '<div class="secondary-speaker"></div><div class="secondary-content"></div>';
    passage.appendChild(block);
  }
  block.hidden = !text && !speaker;
  const speakerEl = block.querySelector('.secondary-speaker');
  speakerEl.hidden = !speaker;
  renderSpeakerName(speakerEl, speaker);
  speakerEl.lang = speaker?.actualLanguage || '';
  const textEl = block.querySelector('.secondary-content');
  textEl.hidden = !text;
  textEl.lang = text?.actualLanguage || '';
  const html = renderTextValue(text);
  textEl.innerHTML = sanitizeRichHtml(html);
}

function refreshSecondaryChoices(choicePayload) {
  const group = state.currentActiveChoiceEl;
  if (!group || !choicePayload) return;
  const options = new Map((choicePayload.options || []).map(option => [option.id, option]));
  group.querySelectorAll('.choice-card-btn').forEach(button => {
    const secondary = options.get(button.dataset.choiceId)?.text?.secondary;
    const label = button.querySelector('.choice-secondary');
    if (!label) return;
    if (secondary?.segments) label.innerHTML = renderTextValue(secondary, '', true);
    else label.textContent = secondary?.content || '';
    label.lang = secondary?.actualLanguage || '';
    label.hidden = !secondary;
  });
}

function renderDirectiveBeat(payload) {
  const passage = document.createElement('div');
  passage.className = 'passage-item passage-directive';

  const tagsDesc = (payload.tags || [])
    .map(t => {
      const parts = (t.positionalArgs || []).map(a => JSON.stringify(a));
      if (t.namedArgs) {
        for (const [k, v] of Object.entries(t.namedArgs)) {
          parts.push(`${k}: ${JSON.stringify(v)}`);
        }
      }
      return `.${t.name}(${parts.join(', ')})`;
    })
    .join(' ');

  passage.innerHTML = `
    <span class="directive-badge">⚡ #${escapeHtml(payload.content || 'pause')}</span>
    <span class="directive-args">${escapeHtml(tagsDesc)}</span>
  `;

  state.currentActivePassageEl = passage;
  el.storyStream.appendChild(passage);
  scrollToBottom();
}

// ==========================================================================
// Typewriter & Fast-Forward Mechanics
// ==========================================================================
function startTypewriter(targetEl, cursorEl, htmlContent, presentation) {
  state.isTyping = true;
  state.currentActiveTypingEl = targetEl;
  state.currentActiveCursorEl = cursorEl;
  state.fullTextHtml = sanitizeRichHtml(htmlContent);

  const typewriterPresentationId = state.currentPresentationId;
  cursorEl.style.display = 'inline-block';

  const render = capturePresentationCallback(html => {
    if (typewriterPresentationId !== state.currentPresentationId) return;
    targetEl.innerHTML = sanitizeRichHtml(html);
    scrollToBottom();
  });
  state.inlinePlayback = inlineText.createInlinePlayback(presentation, render,
    capturePresentationCallback(() => finishTypewriter(typewriterPresentationId)),
    { schedule: setTimeout, unschedule: clearTimeout });
  state.inlinePlayback.start();
}

function fastForwardTypewriter() {
  if (state === primaryReaderState && multiTrackReader.active) {
    return multiTrackReader.routeInput(fastForwardTypewriter);
  }
  if (state.isTyping) return queuePresentationAction('click', true);
}

function endTyping() {
  clearTypewriter();
  state.isTyping = false;
  if (state.currentActiveCursorEl) state.currentActiveCursorEl.style.display = 'none';
}

function revealText() {
  endTyping();
  if (state.currentActiveTypingEl) state.currentActiveTypingEl.innerHTML = sanitizeRichHtml(state.fullTextHtml);
  scrollToBottom();
}

function finishTypewriter(expectedPresentationId) {
  if (expectedPresentationId !== state.currentPresentationId) return;
  endTyping();
  queuePresentationAction('printed');
}

function applyPresentationEvent(event) {
  const { laneId, token, kind } = event;
  const lane = multiTrackReader.lanes.get(laneId);
  const owner = lane?.state || primaryReaderState;
  if ((multiTrackReader.active && !lane) || owner.currentSessionId !== token.sessionId ||
      owner.currentPresentationId !== token.presentationId) return false;
  if (kind === 'fastForward') {
    if (lane) withPresentationContext(lane, revealText);
    else revealText();
  } else if (kind === 'hide') {
    const passage = owner.currentActivePassageEl;
    if (!passage || passage.hidden) return true;
    passage.hidden = true;
    passage.style.display = 'none';
    if (lane?.isPassive) {
      lane.panel.hidden = true;
      multiTrackReader.checkPassiveState();
    }
    if (window.KtoryWasm?.releaseOutput) {
      enqueueSessionOp(async epoch => {
        const result = await window.KtoryWasm.releaseOutput(token.presentationId, token.sessionId);
        if (epoch !== currentSessionEpoch || result?.sessionId !== token.sessionId) return;
        if (lane?.isPassive && owner.currentActivePassageEl === passage) {
          lane.releasedPresentationId = token.presentationId;
          if (owner.executionEnded) multiTrackReader.retireReleasedLane(lane);
        }
        updateState(result, 'clock');
      });
    }
  }
  return true;
}

function getAdvanceHint() {
  return primaryReaderState.uiLocale === 'en'
    ? 'Click or press [Space] to advance ▾'
    : primaryReaderState.uiLocale === 'ja'
      ? 'クリックまたは [Space] で進行 ▾'
      : '点击页面或按 [空格] 推进阅读 ▾';
}

function getSpeakerLanguageTitle(actualLang) {
  if (!actualLang) return '';
  return primaryReaderState.uiLocale === 'en'
    ? `Name Language: ${actualLang}`
    : primaryReaderState.uiLocale === 'ja'
      ? `名前の言語: ${actualLang}`
      : `名字语言：${actualLang}`;
}

function updateTimingHint() {
  const timing = state.timing;
  if (state.status !== 'SuspendedAtBeat' || !timing) return;
  const locale = primaryReaderState.uiLocale;
  let remaining = 0;
  if (timing.phase === 'printing') {
    const lock = timing.fastForwardLockRemaining;
    remaining = Number.isFinite(lock) ? lock : 0;
    if (timing.canClick) {
      el.dockStepHint.textContent = locale === 'en' ? 'Typing... Click to fast-forward' :
        locale === 'ja' ? 'テキスト表示中... クリックで早送り' : '文字呈现中... 点击可快速显示全文';
    } else if (Number.isFinite(lock)) {
      const seconds = lock.toFixed(1);
      el.dockStepHint.textContent = locale === 'en' ? `Fast-forward locked (${seconds}s)...` :
        locale === 'ja' ? `早送り待機中 (${seconds}s)...` : `快显锁定中 (${seconds}s)...`;
    } else {
      el.dockStepHint.textContent = locale === 'en' ? 'Presenting text (fast-forward disabled)...' :
        locale === 'ja' ? 'テキスト表示中 (早送り不可)...' : '文字呈现中 (禁止快显)...';
    }
  } else if (timing.phase === 'holding') {
    const now = readerClocks.now();
    if (state.autoPlay && !timing.autoAdvance) {
      // Reader autoplay waits 2.2 seconds on an ordinary manual beat. A timed
      // hold already supplies its delay; the core still decides when it unlocks.
      state.autoPlayDeadline ??= now + (timing.minimumHoldRemaining > 0 ? 0 : 2200);
    } else {
      state.autoPlayDeadline = null;
    }
    const hostRemaining = state.autoPlayDeadline === null ? 0 : Math.max(0, (state.autoPlayDeadline - now) / 1000);
    const autoRemaining = timing.autoAdvance ? timing.autoAdvanceRemaining : hostRemaining;
    const waitRemaining = timing.minimumHoldRemaining;
    remaining = Math.max(waitRemaining, autoRemaining);
    if (waitRemaining > 0) {
      const seconds = waitRemaining.toFixed(1);
      el.dockStepHint.textContent = locale === 'en' ? `Waiting (${seconds}s)... Click disabled` :
        locale === 'ja' ? `待機中 (${seconds}s)... クリック不可` : `强制停留中 (${seconds}s)... 点击无效`;
    } else if (timing.autoAdvance || state.autoPlayDeadline !== null) {
      const seconds = autoRemaining.toFixed(1);
      el.dockStepHint.textContent = locale === 'en' ? `Auto-advancing (${seconds}s)... Click to advance now` :
        locale === 'ja' ? `自動進行カウントダウン (${seconds}s)... クリックで直ちに進行` :
          `自动推进倒计时 (${seconds}s)... 点击即刻推进`;
    } else {
      el.dockStepHint.textContent = timing.canClick ? getAdvanceHint() : '';
    }
  }
  if (!remaining || timing.phase !== state.countdownPhase) state.countdownStart = 0;
  state.countdownPhase = timing.phase;
  state.countdownStart = Math.max(state.countdownStart, remaining);
  el.dockProgressBar.style.width = remaining > 0
    ? `${(1 - remaining / state.countdownStart) * 100}%` : '0%';
}

// Stage / Viewport Advance Trigger
function handleAdvanceAction() {
  if (state === primaryReaderState && multiTrackReader.active) {
    return multiTrackReader.routeInput(handleAdvanceAction);
  }
  if (state.status !== 'SuspendedAtBeat') return;
  if (!state.timing || state.timing.canClick) {
    const wasHolding = readerStage?.holdRemaining() > 0;
    readerStage?.finish();
    if (wasHolding) return;
  }
  return queuePresentationAction('click');
}

function clearTypewriter() {
  state.inlinePlayback?.cancel();
  state.inlinePlayback = null;
}

function clearTimers() {
  clearTypewriter();
  state.isTyping = false;
  state.countdownPhase = null;
  state.countdownStart = 0;
  state.autoPlayDeadline = null;
  el.dockProgressBar.style.width = '0%';
}

// ==========================================================================
// Choice Menu Rendering (Ink Inline Style)
// ==========================================================================
function renderChoices(choicePayload) {
  retireCurrentSentence();
  clearTimers();
  state.currentActiveTypingEl = null;
  state.currentActiveSpeakerEl = null;
  state.currentActiveCursorEl = null;
  state.currentActivePassageEl = null;
  state.fullTextHtml = '';

  // If there is already an active unselected choice group on screen, remove it before rendering the updated one
  if (state.currentActiveChoiceEl && !state.currentActiveChoiceEl.classList.contains('has-selection')) {
    state.currentActiveChoiceEl.remove();
    state.currentActiveChoiceEl = null;
  }
  const existingUnselected = el.storyStream.querySelector('.choice-group-block:not(.has-selection)');
  if (existingUnselected) {
    existingUnselected.remove();
  }

  const choiceGroup = document.createElement('div');
  choiceGroup.className = 'choice-group-block';
  const choicePresentationId = choicePayload.presentationId || state.currentPresentationId;
  const choiceSessionId = state.currentSessionId;
  choiceGroup.dataset.presentationId = choicePresentationId;
  state.currentActiveChoiceEl = choiceGroup;

  choiceGroup.innerHTML = `
    <div class="choice-group-header">
      <span class="choice-group-title"></span>
      ${choicePayload.isLoop ? '<span class="choice-group-badge">LOOP</span>' : ''}
    </div>
    <div class="choice-options-list"></div>
  `;

  const listEl = choiceGroup.querySelector('.choice-options-list');

  choicePayload.options.forEach((opt, idx) => {
    const btn = document.createElement('button');
    btn.className = 'choice-card-btn';
    btn.disabled = !opt.canSelect;
    btn.dataset.choiceId = opt.id;

    btn.innerHTML = `
      <div class="choice-btn-left">
        <span class="choice-marker">${escapeHtml(opt.marker || '*')}</span>
        <span class="choice-labels">
          <span class="choice-text">${renderTextValue(opt.text?.primary, opt.label, true)}</span>
          <span class="choice-secondary" hidden></span>
        </span>
      </div>
      ${opt.isConsumed ? '<span class="choice-state-tag"></span>' : ''}
    `;

    const label = btn.querySelector('.choice-text');
    if (label) label.lang = opt.text?.primary?.actualLanguage || '';

    btn.addEventListener('click', capturePresentationCallback((e) => {
      e.stopPropagation();
      // Guard: Stale button clicks on old content must not affect new content
      if (state.currentSessionId !== choiceSessionId || state.currentPresentationId !== choicePresentationId ||
        state.currentActiveChoiceEl !== choiceGroup) {
        console.debug('[Ktory] Ignored a choice button from an expired view.');
        return;
      }
      // Immediately disable all buttons in this choice group to prevent double submission
      choiceGroup.querySelectorAll('.choice-card-btn').forEach(b => b.disabled = true);
      btn.classList.add('is-selected');
      choiceGroup.classList.add('has-selection');
      state.currentActiveChoiceEl = null;
      submitChoice(opt.id, choicePresentationId, choiceSessionId);
    }));

    listEl.appendChild(btn);
  });

  el.storyStream.appendChild(choiceGroup);
  refreshSecondaryChoices(choicePayload);
  scrollToBottom();

  updateChoiceLabels(choicePayload);
}

function updateChoiceLabels(choicePayload) {
  const locale = primaryReaderState.uiLocale;
  const isInvestigate = choicePayload.containerName === 'investigate';
  const titleText = isInvestigate
    ? (locale === 'en' ? 'Investigation Hub' : locale === 'ja' ? '調査中 (Investigation Hub)' : '调查中 (Investigation Hub)')
    : (locale === 'en' ? 'Make a Choice' : locale === 'ja' ? '選択してください' : '请做出抉择');

  const group = state.currentActiveChoiceEl;
  const title = group.querySelector('.choice-group-title');
  if (title) title.textContent = titleText;
  group.querySelectorAll('.choice-state-tag').forEach(tag => {
    tag.textContent = locale === 'en' ? '✓ Visited' : locale === 'ja' ? '✓ 探索済み' : '✓ 已探索';
  });
  el.dockStepHint.textContent = primaryReaderState.uiLocale === 'en'
    ? 'Please choose an option (press 1, 2... or click)'
    : primaryReaderState.uiLocale === 'ja'
      ? '選択肢を選んでください (数字キー 1, 2... またはクリック)'
      : '请做出选择 (按数字键 1, 2... 或点击选项)';
}

// ==========================================================================
// Status Updates
// ==========================================================================
const STATUS_LABELS = {
  zh: { Ready: '就绪', SuspendedAtBeat: '等待推进', AwaitingChoice: '等待选择', Completed: '已完成', Error: '出错', WaitingForClock: '等待时钟', WaitingForTrack: '等待辅助结束' },
  en: { Ready: 'Ready', SuspendedAtBeat: 'Waiting to advance', AwaitingChoice: 'Awaiting choice', Completed: 'Completed', Error: 'Error', WaitingForClock: 'Waiting for clock', WaitingForTrack: 'Waiting for auxiliary track' },
  ja: { Ready: '準備完了', SuspendedAtBeat: '進行待ち', AwaitingChoice: '選択待ち', Completed: '完了', Error: 'エラー', WaitingForClock: 'クロック待ち', WaitingForTrack: '補助トラック待ち' }
};

function statusLabel(status, locale) {
  const labels = STATUS_LABELS[locale] || STATUS_LABELS.en;
  return labels[status] || status;
}

function updateDockStatus(status) {
  el.dockStatusText.textContent = statusLabel(status, primaryReaderState.uiLocale);
  el.dockStatusDot.dataset.status = status;
}

// Helpers
function showInlineError(message) {
  if (primaryReaderElements.editorErrorMessage) {
    primaryReaderElements.editorErrorMessage.textContent = message;
  }
  if (primaryReaderElements.editorErrorBanner) {
    primaryReaderElements.editorErrorBanner.hidden = false;
  }
}

function clearInlineError() {
  if (primaryReaderElements.editorErrorMessage) {
    primaryReaderElements.editorErrorMessage.textContent = '';
  }
  if (primaryReaderElements.editorErrorBanner) {
    primaryReaderElements.editorErrorBanner.hidden = true;
  }
}

function reportSessionError(message) {
  hideStoryCompletion();
  multiTrackReader.reset();
  readerClocks.reset();
  clearTimers();
  state.status = 'Error';
  state.choice = null;
  updateDockStatus('Error');
  if (window.ktoryReaderHost) {
    window.ktoryReaderHost.onError(message);
    return;
  }
  showInlineError(message);
  readerEditor.open();
}

function scrollToBottom() {
  requestAnimationFrame(() => {
    el.readerViewport.scrollTop = el.readerViewport.scrollHeight;
  });
}

function escapeHtml(str) {
  return inlineText.escapeHtml(str);
}

// A presentation renderer per lane, sharing the single-track display policies
// above. Narrative execution remains entirely in Core and crosses one serial
// request queue. A refreshed snapshot is not an instruction to replay a beat.
class MultiTrackReader {
  constructor() {
    this.active = false;
    this.lanes = new Map();
    this.container = null;
    this.lyricsDock = null;
    this.lyricsScrim = null;
  }

  ensureLyricsDock() {
    if (!this.lyricsDock) {
      let dock = document.getElementById('readerLyricsDock');
      let scrim = document.getElementById('readerLyricsScrim');
      if (!dock) {
        scrim = document.createElement('div');
        scrim.className = 'lyrics-gradient-scrim';
        scrim.id = 'readerLyricsScrim';
        scrim.setAttribute('aria-hidden', 'true');

        dock = document.createElement('aside');
        dock.className = 'reader-lyrics-dock';
        dock.id = 'readerLyricsDock';
        dock.setAttribute('role', 'region');
        dock.setAttribute('aria-label', 'Lyrics');

        const floatingDock = document.getElementById('floatingDock');
        if (floatingDock && floatingDock.parentNode) {
          floatingDock.parentNode.insertBefore(scrim, floatingDock);
          floatingDock.parentNode.insertBefore(dock, floatingDock);
        } else if (document.body) {
          document.body.appendChild(scrim);
          document.body.appendChild(dock);
        }
      }
      this.lyricsDock = dock;
      this.lyricsScrim = scrim;
    }
    this.lyricsDock.hidden = false;
    if (this.lyricsScrim) {
      this.lyricsScrim.hidden = false;
      this.lyricsScrim.classList?.add?.('visible');
    }
    const readerContainer = document.getElementById('readerContainer');
    if (readerContainer) {
      readerContainer.classList?.add?.('has-passive-lyrics');
    }
    return this.lyricsDock;
  }

  checkPassiveState() {
    const hasPassive = [...this.lanes.values()].some(lane => lane.isPassive && !lane.panel.hidden && !lane.panel?.classList?.contains('lane-completed'));
    if (!hasPassive) {
      if (this.lyricsDock) this.lyricsDock.hidden = true;
      if (this.lyricsScrim) {
        this.lyricsScrim.classList.remove('visible');
        this.lyricsScrim.hidden = true;
      }
      const readerContainer = document.getElementById('readerContainer');
      if (readerContainer) {
        readerContainer.classList?.remove?.('has-passive-lyrics');
      }
    } else {
      if (this.lyricsDock) this.lyricsDock.hidden = false;
      if (this.lyricsScrim) {
        this.lyricsScrim.hidden = false;
        this.lyricsScrim.classList?.add?.('visible');
      }
      const readerContainer = document.getElementById('readerContainer');
      if (readerContainer) {
        readerContainer.classList?.add?.('has-passive-lyrics');
      }
    }
    if (this.container) {
      const activeInteractiveCount = [...this.lanes.values()].filter(lane => !lane.isPassive && lane.panel.style.display !== 'none' && !lane.panel?.classList?.contains('lane-completed')).length;
      if (activeInteractiveCount === 0) {
        this.container.style.display = 'none';
      } else {
        this.container.style.display = '';
        this.container.classList?.toggle?.('single-interactive-lane', activeInteractiveCount === 1);
      }
    }
  }

  reset() {
    for (const lane of this.lanes.values()) {
      this.retire(lane);
    }
    this.lanes.clear();
    this.active = false;
    this.container = null;
    if (this.lyricsDock) {
      this.lyricsDock.innerHTML = '';
      this.lyricsDock.hidden = true;
    }
    if (this.lyricsScrim) {
      this.lyricsScrim.classList?.remove?.('visible');
      this.lyricsScrim.hidden = true;
    }
    const readerContainer = document.getElementById('readerContainer');
    if (readerContainer) {
      readerContainer.classList?.remove?.('has-passive-lyrics');
    }
  }

  retire(lane) {
    withPresentationContext(lane, () => {
      clearTimers();
      state.currentPresentationId = 0;
      state.status = 'Completed';
      state.currentActiveChoiceEl?.querySelectorAll('.choice-card-btn').forEach(button => button.disabled = true);
      lane.advance.hidden = true;
      lane.panel.classList.add('lane-completed');
      lane.elements.dockStepHint.textContent = '';
    });
    if (window.ktoryReaderHost) {
      lane.panel.remove();
    } else if (lane.isPassive) {
      lane.panel.remove();
      this.checkPassiveState();
    } else if (lane.shouldHide) {
      lane.panel.remove();
    }
  }

  retireReleasedLane(lane) {
    if (!lane.isPassive || lane.releasedPresentationId !== lane.state.currentPresentationId) return;
    this.lanes.delete(lane.state.laneId);
    this.retire(lane);
  }

  createLane(presentation, isPassive = false, shouldHide = false) {
    const panel = document.createElement('section');
    panel.className = isPassive ? 'reader-lane passive-lyrics-lane' : 'reader-lane';
    panel.dataset.laneId = presentation.laneId;
    if (shouldHide) panel.style.display = 'none';
    const titleText = presentation.laneId === 'root' ? 'Story' : presentation.laneName;
    const title = document.createElement('h3');
    title.className = isPassive ? 'lyrics-badge-row' : 'reader-lane-title';
    if (isPassive) {
      title.innerHTML = `<span class="lyrics-badge-glyph">♫</span><span class="lyrics-badge-title">${escapeHtml(titleText)}</span>`;
    } else {
      title.textContent = titleText;
    }
    const stream = document.createElement('div');
    stream.className = isPassive ? 'lane-stream lyrics-stream' : 'lane-stream';
    const hint = document.createElement('div');
    hint.className = isPassive ? 'lane-hint lyrics-hint' : 'lane-hint';
    if (isPassive) hint.hidden = true;
    const progress = document.createElement('div');
    progress.className = isPassive ? 'lane-progress lyrics-progress' : 'lane-progress';
    if (isPassive) progress.style.display = 'none';
    const advance = document.createElement('button');
    advance.className = 'lane-advance';
    advance.type = 'button';
    advance.dataset.i18n = 'continueLabel';
    advance.textContent = (PORTAL_I18N[primaryReaderState.uiLocale] || PORTAL_I18N.en).continueLabel;
    if (isPassive) advance.hidden = true;
    panel.appendChild(title);
    panel.appendChild(stream);
    panel.appendChild(progress);
    panel.appendChild(hint);
    panel.appendChild(advance);
    if (isPassive) {
      const lyricsDock = this.ensureLyricsDock();
      lyricsDock.appendChild(panel);
    } else if (this.container) {
      this.container.appendChild(panel);
    }
    const lane = {
      panel, advance, requiresInput: presentation.requiresInput, isPassive, shouldHide,
      state: {
        ...primaryReaderState, laneId: presentation.laneId, currentPresentationId: 0,
        isTyping: false, inlinePlayback: null, timing: null,
        currentActivePassageEl: null, currentActiveTypingEl: null, currentActiveSpeakerEl: null,
        currentActiveCursorEl: null, currentActiveChoiceEl: null, fullTextHtml: ''
      },
      elements: {
        ...primaryReaderElements, storyStream: stream, dockStepHint: hint, dockProgressBar: progress
      }
    };
    withPresentationContext(lane, () => advance.addEventListener('click', capturePresentationCallback(event => {
      event.stopPropagation();
      if (lane.requiresInput) handleAdvanceAction();
    })));

    return lane;
  }

  syncOutputs(snapshot, languageRefresh) {
    const newSession = this.outputSession !== snapshot.sessionId;
    let reconcileRetained = newSession || languageRefresh === 'observe';
    if (newSession) {
      this.reset();
      this.outputSession = snapshot.sessionId;
      this.lastOutputSequence = 0;
    }
    if (!this.active) {
      clearTimers();
      this.active = true;
      this.container = document.createElement('div');
      this.container.className = 'parallel-reader';
      primaryReaderElements.storyStream.appendChild(this.container);
    }

    const ensureLane = presentation => {
      const id = presentation.laneId ?? presentation.trackId;
      let lane = this.lanes.get(id);
      if (!lane) {
        const isMain = presentation.isMain === true;
        lane = this.createLane({ ...presentation, laneId: id,
          laneName: presentation.laneName ?? presentation.trackName ?? id,
          requiresInput: isMain }, !isMain, false);
        lane.isMain = isMain;
        if (!isMain) lane.panel.hidden = true;
        this.lanes.set(id, lane);
      }
      return lane;
    };
    const display = (presentation, refresh = false) => {
      const lane = ensureLane(presentation);
      const token = presentation.token;
      if (!token) return;
      const isNew = lane.state.currentSessionId !== token.sessionId ||
        lane.state.currentPresentationId !== token.presentationId;
      if (refresh && isNew) return;
      const change = presentation.languageChange ??
        (languageRefresh === 'secondary' ? 'SecondaryOnly' : 'PrimaryChanged');
      const primaryChanged = change === 'PrimaryChanged' || change === 2;
      const secondaryChanged = change === 'SecondaryOnly' || change === 1;
      withPresentationContext(lane, () => {
        if (isNew) clearTimers();
        Object.assign(state, {
          currentSessionId: token.sessionId, currentPresentationId: token.presentationId,
          payload: prepareReaderPayload(presentation.payload), choice: presentation.choice,
          secondaryLocale: snapshot.secondaryLanguage
        });
        if (!refresh) {
          state.executionEnded = false;
          state.status = presentation.choice ? 'AwaitingChoice' : 'SuspendedAtBeat';
        }
        lane.requiresInput = lane.isMain && !state.executionEnded;
        lane.advance.hidden = !lane.requiresInput || state.status !== 'SuspendedAtBeat';
        if (state.choice) {
          if (refresh && secondaryChanged) refreshSecondaryChoices(state.choice);
          else if (isNew || (refresh && primaryChanged)) renderChoices(state.choice);
        } else if (state.payload) {
          if (isNew && hasPrintingContent(state.payload)) lane.panel.hidden = false;
          if (refresh && secondaryChanged) renderSecondaryText(state.payload);
          else if (isNew) renderBeat(state.payload);
          else if (refresh && primaryChanged) renderBeat(state.payload, true);
        }
      });
    };
    const endExecution = lane => {
      lane.requiresInput = false;
      lane.advance.hidden = true;
      lane.state.status = 'Completed';
      lane.state.executionEnded = true;
      // Printing and display lifetime may continue. Only input/advance work is retired.
      lane.state.timing = null;
      lane.state.autoPlayDeadline = null;
      lane.state.currentActiveChoiceEl?.querySelectorAll('.choice-card-btn').forEach(button => button.disabled = true);
      this.retireReleasedLane(lane);
    };

    for (const output of snapshot.outputEvents || []) {
      if (output.sessionId !== snapshot.sessionId || output.sequence <= this.lastOutputSequence) continue;
      if (output.sequence !== this.lastOutputSequence + 1) reconcileRetained = true;
      this.lastOutputSequence = output.sequence;
      const kind = typeof output.kind === 'number'
        ? ['Content', 'LanguageRefresh', 'TrackEnded', 'SessionEnded', 'SnapshotRestored'][output.kind] : output.kind;
      if (kind === 'Content' || kind === 'LanguageRefresh' || kind === 'SnapshotRestored') display(output, kind === 'LanguageRefresh');
      else if (kind === 'TrackEnded') {
        const lane = this.lanes.get(output.trackId);
        if (lane) endExecution(lane);
      } else if (kind === 'SessionEnded') {
        for (const lane of this.lanes.values()) endExecution(lane);
      }
    }

    // Snapshots support initial observation/reconnection, never replay an existing beat's effects.
    if (reconcileRetained) {
      const latest = new Map((snapshot.retainedPresentations || []).map(p => [p.laneId, p]));
      for (const presentation of latest.values()) {
        const shown = this.lanes.get(presentation.laneId)?.state;
        if (!shown || shown.currentPresentationId < presentation.token.presentationId) display(presentation);
      }
    }
    const active = new Map((snapshot.activePresentations || []).map(p => [p.laneId, p]));
    const gates = new Map((snapshot.pendingClockGates || []).map(gate => [gate.laneId, gate]));
    for (const gate of gates.values()) {
      const lane = ensureLane({ ...gate, isMain: gate.isMain ?? gate.laneId === 'root' });
      lane.clockGate = gate;
      lane.requiresInput = false;
      lane.advance.hidden = !lane.requiresInput;
      lane.state.status = 'WaitingForClock';
      lane.state.timing = null;
      lane.state.autoPlayDeadline = null;
      lane.elements.dockProgressBar.style.width = '0%';
      lane.state.clockGate = gate;
      lane.state.requiresInput = lane.requiresInput;
      lane.state.currentSessionId = snapshot.sessionId;
      // A gate has an execution token; it must not replace a displayed lyric's token.
      if (!lane.state.currentPresentationId) lane.state.currentPresentationId = gate.token.presentationId;
      const hint = readerClocks.waitHint(gate, primaryReaderState.uiLocale);
      lane.elements.dockStepHint.textContent = hint;
      lane.panel.title = gate.sourceName ? hint : '';
    }
    for (const [id, lane] of this.lanes) {
      if (gates.has(id)) continue;
      lane.clockGate = null;
      lane.panel.title = '';
      if (active.has(id)) {
        const presentation = active.get(id);
        if (lane.state.currentPresentationId !== presentation.token.presentationId) display(presentation);
        lane.requiresInput = lane.isMain;
        lane.advance.hidden = !lane.isMain || Boolean(presentation.choice);
        lane.state.timing = presentation.timing ?? (lane.isMain ? snapshot.timing : null);
        withPresentationContext(lane, updateTimingHint);
      } else {
        lane.requiresInput = false;
        lane.advance.hidden = true;
        lane.state.timing = null;
        lane.state.autoPlayDeadline = null;
      }
    }
    if (snapshot.status === 'Completed' || snapshot.status === 'Error') {
      for (const lane of this.lanes.values()) endExecution(lane);
      if (window.ktoryReaderHost) primaryReaderElements.storyCompletedBanner.hidden = snapshot.status !== 'Completed';
    }
    this.checkPassiveState();
    this.updateDock();
    scrollToBottom();
    return true;
  }

  sync(snapshot, languageRefresh) {
    // Current multi-head snapshots always carry ordered output delivery. Legacy
    // single-beat responses still use the primary renderer below this adapter.
    if (!Array.isArray(snapshot.outputEvents)) return false;
    return this.syncOutputs(snapshot, languageRefresh);
  }

  interactiveLane(requireInput = false) {
    if (requireInput) {
      return [...this.lanes.values()].find(lane => !lane.isPassive && lane.panel.style.display !== 'none' && lane.requiresInput) ||
             [...this.lanes.values()].find(lane => lane.requiresInput) ||
             null;
    }
    return [...this.lanes.values()].find(lane => !lane.isPassive && lane.panel.style.display !== 'none' && lane.requiresInput) ||
           [...this.lanes.values()].find(lane => !lane.isPassive && lane.panel.style.display !== 'none') ||
           [...this.lanes.values()][0];
  }

  routeInput(action) {
    const lane = this.interactiveLane(true);
    if (lane) return withPresentationContext(lane, action);
  }

  chooseNumber(number) {
    const lane = this.interactiveLane(true);
    const option = Number.isInteger(number) && number >= 1 ? lane?.state.choice?.options[number - 1] : null;
    if (option?.canSelect) return withPresentationContext(lane, () => submitChoice(option.id));
  }

  toggleAutoPlay() {
    const enabled = !primaryReaderState.autoPlay;
    primaryReaderState.autoPlay = enabled;
    primaryReaderElements.btnAutoPlay.classList.toggle('active', enabled);
    primaryReaderElements.btnAutoPlay.setAttribute('aria-pressed', String(enabled));
    for (const lane of this.lanes.values()) {
      lane.state.autoPlay = enabled;
      withPresentationContext(lane, updateTimingHint);
    }
    readerClocks.schedule();
    this.updateDock();
  }

  updateDock() {
    if (!this.active) return;
    const lane = this.interactiveLane();
    const elements = primaryReaderElements;
    elements.dockStatusText.textContent = statusLabel(primaryReaderState.status, primaryReaderState.uiLocale);
    elements.dockStatusDot.dataset.status = primaryReaderState.status;
    elements.dockStepHint.textContent = lane?.elements.dockStepHint.textContent ||
      (primaryReaderState.uiLocale === 'zh' ? '各轨道独立推进中' : primaryReaderState.uiLocale === 'ja' ? '各トラックを再生中' : 'Tracks running independently');
    if (primaryReaderState.status === 'Completed' || primaryReaderState.status === 'WaitingForTrack') {
      elements.dockStepHint.textContent = statusLabel(primaryReaderState.status, primaryReaderState.uiLocale);
      if (lane) lane.elements.dockStepHint.textContent = elements.dockStepHint.textContent;
    }
    if (primaryReaderState.status === 'WaitingForClock' || primaryReaderState.status === 'WaitingForTrack') {
      const unavailable = readerClocks.gates.find(gate => {
        const source = gate.sourceName || readerClocks.clocks.get(gate.clockId)?.sourceName;
        return source && (source !== 'music.position' || readerClocks.readMusicPosition() === null);
      });
      if (unavailable) elements.dockStepHint.textContent = readerClocks.waitHint(unavailable, primaryReaderState.uiLocale);
    }
    elements.dockLocaleTag.textContent = (lane?.state.payload?.actualLanguage || 'RAW').toUpperCase();
    elements.dockProgressBar.style.width = lane?.elements.dockProgressBar.style.width || '0%';
  }

  findToken(token) {
    return [...this.lanes.values()].find(lane => lane.state.currentSessionId === token.sessionId &&
      lane.state.currentPresentationId === token.presentationId);
  }
}

const multiTrackReader = new MultiTrackReader();

class ReaderClocks {
  constructor() {
    this.sessionId = '';
    this.gates = [];
    this.clocks = new Map();
    this.timing = null;
    this.hasPendingDisplayLifetime = false;
    this.pendingSessionId = '';
    this.timer = null;
  }

  now() { return typeof performance !== 'undefined' ? performance.now() : Date.now(); }

  reset() {
    clearInterval(this.timer);
    this.timer = null;
    this.sessionId = '';
    this.gates = [];
    this.clocks.clear();
    this.timing = null;
    this.hasPendingDisplayLifetime = false;
    this.pendingSessionId = '';
  }

  captureInput() {
    const sampledAt = this.now();
    const deltaTime = Math.max(0, (sampledAt - this.sampledAt) / 1000);
    this.sampledAt = sampledAt;
    const sourcePositions = {};
    for (const clock of this.clocks.values()) {
      if (clock.sourceName === 'music.position') sourcePositions[clock.sourceName] = this.readMusicPosition();
    }
    return { deltaTime, sourcePositions };
  }

  sync(snapshot) {
    if (!snapshot.sessionId || snapshot.status === 'Error') {
      this.reset();
      return;
    }
    if (this.sessionId !== snapshot.sessionId) {
      this.reset();
      this.sessionId = snapshot.sessionId;
      this.sampledAt = this.now();
    }
    this.clocks = new Map((snapshot.clocks || []).map(clock => [clock.clockId, clock]));
    this.gates = snapshot.pendingClockGates || [];
    this.timing = snapshot.timing;
    this.hasPendingDisplayLifetime = Boolean(snapshot.hasPendingDisplayLifetime);
    this.schedule();
  }

  hasTimedPresentation() {
    const timing = this.timing;
    return this.hasPendingDisplayLifetime || timing?.phase === 'completed' ||
      (timing?.phase === 'printing' && Number.isFinite(timing.fastForwardLockRemaining) && timing.fastForwardLockRemaining > 0) ||
      (timing?.phase === 'holding' && (timing.minimumHoldRemaining > 0 || timing.autoAdvance || primaryReaderState.autoPlay));
  }

  schedule() {
    const needsTimer = this.sessionId && window.KtoryWasm?.tick && (this.hasTimedPresentation() ||
      this.gates.some(gate => {
        const source = gate.sourceName || this.clocks.get(gate.clockId)?.sourceName;
        return !source || source === 'music.position';
      }));
    if (needsTimer && this.timer === null) {
      this.timer = setInterval(() => this.tick(), 25);
    } else if (!needsTimer && this.timer !== null) {
      clearInterval(this.timer);
      this.timer = null;
    }
  }

  readMusicPosition() {
    // This is the BGM player's actual media position, including pause and seek.
    // Missing/loading/failed players have no value; never substitute wall time.
    return readerStage?.time() ?? null;
  }

  waitHint(gate, locale = 'en') {
    const clock = this.clocks.get(gate.clockId);
    const source = gate.sourceName || clock?.sourceName;
    const label = `${gate.clockName ?? source ?? 'clock'} ≥ ${gate.position}`;
    if (source && source !== 'music.position') {
      return locale.startsWith('zh') ? `等待 ${label}；Reader 无法解析来源 ${source}` :
        locale.startsWith('ja') ? `${label} を待機中：Reader は参照元 ${source} を解釈できません` :
        `Waiting: ${label}; Reader cannot resolve source ${source}`;
    }
    if (source && this.readMusicPosition() === null) {
      return locale.startsWith('zh') ? `等待 ${label}；BGM 播放器暂无可用进度` :
        locale.startsWith('ja') ? `${label} を待機中：BGM の再生位置を取得できません` :
        `Waiting: ${label}; BGM playback position is unavailable`;
    }
    return locale.startsWith('zh') ? `等待：${label}` : locale.startsWith('ja') ? `待機：${label}` : `Waiting: ${label}`;
  }

  tick() {
    const runtime = window.KtoryWasm;
    const sessionId = this.sessionId;
    if (!runtime?.tick || !sessionId || this.pendingSessionId === sessionId || readerStage?.holdRemaining() > 0) return;
    const clockChanged = this.gates.some(gate => {
      const clock = this.clocks.get(gate.clockId);
      const source = gate.sourceName || clock?.sourceName;
      return !source || (source === 'music.position' && this.readMusicPosition() !== (clock?.position ?? null));
    });
    if (!this.hasTimedPresentation() && !clockChanged) return;
    this.pendingSessionId = sessionId;
    return enqueueSessionOp(async epoch => {
      try {
        await this.runTick(runtime, sessionId, epoch);
        if (epoch === currentSessionEpoch && sessionId === this.sessionId) {
          const main = multiTrackReader.active ? multiTrackReader.interactiveLane(true)?.state : primaryReaderState;
          if (main?.autoPlay && main.currentSessionId === sessionId && main.status === 'SuspendedAtBeat' &&
              main.timing?.phase === 'holding' && main.timing.canClick && !main.timing.autoAdvance &&
              main.autoPlayDeadline !== null && this.now() >= main.autoPlayDeadline) {
            const data = await runtime.requestAdvance(main.currentPresentationId, sessionId);
            if (epoch === currentSessionEpoch && data) updateState(data, 'clock');
          }
        }
      } catch (error) {
        if (epoch === currentSessionEpoch) reportSessionError(error.message || String(error));
      } finally {
        if (sessionId === this.pendingSessionId) this.pendingSessionId = '';
      }
    });
  }

  async runTick(runtime, sessionId, epoch) {
    if (epoch !== currentSessionEpoch || sessionId !== this.sessionId) return;
    const { deltaTime, sourcePositions } = this.captureInput();
    const data = await runtime.tick(deltaTime, sessionId, sourcePositions);
    if (epoch === currentSessionEpoch && sessionId === this.sessionId && data) updateState(data, 'clock');
  }
}

const readerClocks = new ReaderClocks();
