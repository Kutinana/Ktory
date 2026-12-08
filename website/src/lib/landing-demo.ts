import type { createKtoryWasm, KtoryRuntime, KtorySession, SessionState, Tag } from '../../../packages/ktory-wasm/ktory-wasm';
import { createInlinePlayback, inlinePresentation } from '../../../src/Ktory.Reader/wwwroot/inline-text.mjs';
import type { TranslationDictionary } from '../i18n/translations';
import type { loadHighlighter } from './demo-highlighting';

function describeTag(tag: Tag) {
  const args = [
    ...tag.positionalArgs.map(value => JSON.stringify(value)),
    ...Object.entries(tag.namedArgs).map(([key, value]) => `${key}=${JSON.stringify(value)}`),
  ];
  return args.length ? `.${tag.name}(${args.join(', ')})` : `.${tag.name}`;
}

export function mountDemo(container: HTMLElement) {
  const element = <T extends HTMLElement = HTMLElement>(id: string) => container.querySelector<T>('#' + id)!;
  const source = element<HTMLTextAreaElement>('demo-source');
  const highlight = element('demo-highlight');
  const status = element('demo-step-badge');
  const location = element('demo-step-num');
  const speaker = element('demo-speaker');
  const text = element('demo-text');
  const diagnostics = element('demo-diagnostics');
  const choices = element('demo-choice-options-list');
  const tags = element('demo-tags-container');
  const next = element<HTMLButtonElement>('btn-next');
  const restart = element<HTMLButtonElement>('btn-restart');
  const labels: TranslationDictionary['demo'] = JSON.parse(container.dataset.i18n!);
  let loading: Promise<KtoryRuntime> | undefined;
  let session: KtorySession;
  let state: SessionState | undefined;
  let version = 0;
  let lastClock = 0;
  let editTimer: number;
  let clockTimer: number;
  let shownText: string | undefined;
  let playback: ReturnType<typeof createInlinePlayback> | undefined;
  let fastForwardAt = 0;
  let highlighter: ReturnType<typeof loadHighlighter> | undefined;

  const syncScroll = () => {
    highlight.scrollTop = source.scrollTop;
    highlight.scrollLeft = source.scrollLeft;
  };
  source.addEventListener('scroll', syncScroll);
  function showLine(number?: number) {
    highlight.querySelector('.current')?.classList.remove('current');
    if (!number) return;
    const row = highlight.children[number - 1] as HTMLElement | undefined;
    if (!row) return;
    row.classList.add('current');
    if (document.activeElement !== source) {
      const bottom = row.offsetTop + row.offsetHeight;
      if (row.offsetTop < source.scrollTop) source.scrollTop = row.offsetTop;
      else if (bottom > source.scrollTop + source.clientHeight) source.scrollTop = bottom - source.clientHeight;
      syncScroll();
    }
  }
  async function colorSource(revision: number) {
    highlighter ??= import('./demo-highlighting').then(module => module.loadHighlighter())
      .catch(error => { highlighter = undefined; throw error; });
    const renderer = await highlighter;
    if (revision !== version) return;
    highlight.replaceChildren(...renderer.highlightLines(source.value).map((html: string) => {
      const row = document.createElement('span');
      row.innerHTML = html; // The shared TextMate renderer escapes the source before adding token spans.
      return row;
    }));
    source.parentElement!.classList.add('colored');
    showLine(state?.payload?.lineNumber ?? state?.choice?.lineNumber);
    syncScroll();
  }
  function clearOutput() {
    state = undefined;
    playback?.cancel();
    playback = undefined;
    shownText = undefined;
    window.clearTimeout(clockTimer);
    speaker.textContent = text.textContent = location.textContent = '';
    choices.replaceChildren();
    tags.replaceChildren();
    element('demo-tags-box').classList.add('hidden');
    element('demo-choice-box').classList.add('hidden');
    next.disabled = true;
    showLine();
  }
  function fail(error: unknown) {
    clearOutput();
    status.textContent = 'Error';
    const message = error instanceof Error ? error.message : String(error);
    if (!diagnostics.textContent?.includes(message)) {
      diagnostics.textContent = [diagnostics.textContent, message].filter(Boolean).join('\n');
    }
  }
  function elapsed() {
    const now = performance.now();
    const seconds = (now - lastClock) / 1000;
    lastClock = now;
    return seconds;
  }
  function renderDialogue(turn: SessionState) {
    const { payload } = turn;
    const identity = payload ? `${turn.sessionId}:${payload.presentationId}` : undefined;
    if (identity !== undefined && identity === shownText) return;
    shownText = identity;
    playback?.cancel();
    playback = undefined;
    if (!payload) {
      speaker.textContent = '';
      text.textContent = turn.status === 'Completed' ? labels.scriptCompleted : '';
      return;
    }
    speaker.innerHTML = inlinePresentation(payload.speakerName?.primary, payload.speaker ?? labels.narratorDefault).html;
    const presentation = inlinePresentation(payload.text?.primary, payload.content);
    if (!presentation.hasTags) {
      text.innerHTML = presentation.html;
      return;
    }
    const skippable = payload.tags.find(tag => tag.name.toLowerCase() === 'skippable');
    fastForwardAt = skippable?.namedArgs.enabled === false
      ? skippable.namedArgs.seconds === undefined ? Infinity : performance.now() + Number(skippable.namedArgs.seconds) * 1000
      : 0;
    playback = createInlinePlayback(presentation, html => { text.innerHTML = html; }, () => { playback = undefined; });
    playback.start();
  }
  function render(turn: SessionState) {
    state = turn;
    const { payload, choice } = turn;
    status.textContent = turn.status;
    const line = payload?.lineNumber ?? choice?.lineNumber;
    location.textContent = line ? `${labels.line} ${line}` : '';
    showLine(line);
    renderDialogue(turn);
    const attached = payload?.tags ?? choice?.tags ?? [];
    tags.replaceChildren(...attached.map(tag => {
      const span = document.createElement('span');
      span.className = 'px-2 py-1 rounded border border-[var(--color-border)] text-xs font-mono';
      span.textContent = describeTag(tag);
      return span;
    }));
    element('demo-tags-box').classList.toggle('hidden', !attached.length);
    choices.replaceChildren(...(choice?.options ?? []).map(option => {
      const button = document.createElement('button');
      button.type = 'button';
      button.disabled = !option.canSelect;
      button.className = 'w-full text-left p-3 rounded-lg border border-[var(--color-border)] hover:bg-[var(--color-surface)] disabled:opacity-50';
      button.innerHTML = inlinePresentation(option.text?.primary, option.label).html;
      button.onclick = () => act(turn, 'choice', option.id);
      return button;
    }));
    element('demo-choice-box').classList.toggle('hidden', !choice);
    next.disabled = turn.status !== 'SuspendedAtBeat' && !choice?.isLoop;
    element('btn-next-label').textContent = choice?.isLoop ? labels.breakLoop : labels.nextBtn;
    // Built-in clocks receive elapsed time. External gates wait for their host source.
    if (turn.pendingClockGates.some(gate => !gate.sourceName)) {
      clockTimer = window.setTimeout(() => act(turn, 'clock'), 100);
    }
  }
  async function act(turn: SessionState, action: 'step' | 'choice' | 'break' | 'clock', id?: string) {
    if (turn !== state) return;
    state = undefined;
    window.clearTimeout(clockTimer);
    const revision = version;
    const token = [turn.presentationId, turn.sessionId, elapsed()] as const;
    try {
      const result = action === 'clock' ? await session.advanceClocks(token[2], turn.sessionId)
        : action === 'choice' ? await session.choice(id!, ...token)
        : await session[action](...token);
      if (revision === version && result.status) render(result);
    } catch (error) {
      if (revision === version) fail(error);
    }
  }
  async function run() {
    const revision = ++version;
    window.clearTimeout(editTimer);
    clearOutput();
    diagnostics.textContent = '';
    status.textContent = labels.loading;
    restart.disabled = true;
    try {
      loading ??= import(/* @vite-ignore */ container.dataset.wrapper!)
        .then((module: { createKtoryWasm: typeof createKtoryWasm }) => module.createKtoryWasm(container.dataset.wasm!))
        .catch(error => { loading = undefined; throw error; });
      const runtime = await loading;
      if (revision !== version) return;
      session ??= runtime.createSession();
      diagnostics.textContent = runtime.lint(source.value)
        .map(item => `${labels.line} ${item.line} · ${item.code} · ${item.message}`).join('\n');
      const result = await session.start(source.value, container.dataset.locale, null, null, 1);
      if (revision === version) {
        lastClock = performance.now();
        render(result);
      }
    } catch (error) {
      if (revision === version) fail(error);
    } finally {
      if (revision === version) restart.disabled = false;
    }
  }

  source.addEventListener('input', () => {
    ++version;
    window.clearTimeout(editTimer);
    clearOutput();
    diagnostics.textContent = '';
    status.textContent = labels.loading;
    source.parentElement!.classList.remove('colored');
    editTimer = window.setTimeout(() => {
      void run();
      void colorSource(version).catch(error => console.warn('[Ktory] Highlighting unavailable', error));
    }, 200);
  });
  restart.onclick = () => {
    void run();
    if (!source.parentElement!.classList.contains('colored')) {
      void colorSource(version).catch(error => console.warn('[Ktory] Highlighting unavailable', error));
    }
  };
  next.onclick = () => {
    if (!state) return;
    if (playback?.running) {
      if (performance.now() >= fastForwardAt) playback.finish();
    } else {
      void act(state, state.choice?.isLoop ? 'break' : 'step');
    }
  };
  window.addEventListener('keydown', event => {
    if (event.code === 'Space' && event.target === document.body && !next.disabled) {
      event.preventDefault();
      next.click();
    }
  });
  window.addEventListener('pagehide', event => {
    if (event.persisted) return;
    ++version;
    playback?.cancel();
    window.clearTimeout(clockTimer);
    window.clearTimeout(editTimer);
    session?.dispose();
  });
  void run();
}
