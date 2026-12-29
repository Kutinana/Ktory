import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {chromium} from 'playwright-core';

const playerDir = new URL('../../packages/ktory-web-player/', import.meta.url);

const mockWasmModule = `
const STEPS = [
  {
    status: 'SuspendedAtBeat',
    presentationId: 1,
    lineNumber: 1,
    speaker: 'Elena',
    text: 'Opening line of the story.',
    secondary: '物語の最初の一行。',
    choice: null,
  },
  {
    status: 'SuspendedAtBeat',
    presentationId: 2,
    lineNumber: 2,
    speaker: 'Elena',
    text: 'Second line after keyboard advance.',
    secondary: 'キーボードで進んだ二行目。',
    choice: null,
  },
  {
    status: 'SuspendedAtBeat',
    presentationId: 3,
    lineNumber: 3,
    speaker: 'Elena',
    text: 'Third line before the branch.',
    secondary: '分岐の前の三行目。',
    choice: null,
  },
  {
    status: 'AwaitingChoice',
    presentationId: 4,
    lineNumber: 4,
    speaker: 'Elena',
    text: 'Third line before the branch.',
    secondary: '分岐の前の三行目。',
    choice: {
      presentationId: 4,
      lineNumber: 4,
      options: [
        {
          id: 'lantern',
          canSelect: true,
          lineNumber: 5,
          text: {
            primary: {content: 'Take the lantern', actualLanguage: 'en'},
            secondary: {content: 'ランタンを取る', actualLanguage: 'ja'},
          },
        },
        {
          id: 'wait',
          canSelect: true,
          lineNumber: 6,
          text: {
            primary: {content: 'Wait in the hall', actualLanguage: 'en'},
          },
        },
      ],
    },
  },
  {
    status: 'SuspendedAtBeat',
    presentationId: 5,
    lineNumber: 7,
    speaker: 'Elena',
    text: 'You picked the lantern path.',
    secondary: 'ランタンの道を選んだ。',
    choice: null,
  },
  {
    status: 'Completed',
    presentationId: 6,
    lineNumber: 8,
    speaker: null,
    text: null,
    secondary: null,
    choice: null,
  },
];

window.__mockMetrics = {clicks: 0, choices: 0, starts: 0, restores: 0};

function makeState(sessionId, index) {
  const step = STEPS[Math.min(index, STEPS.length - 1)];
  const payload = step.text ? {
    presentationId: step.presentationId,
    lineNumber: step.lineNumber,
    stepType: 0,
    speakerId: step.speaker ? 'elena' : null,
    speakerName: step.speaker ? {primary: {content: step.speaker, actualLanguage: 'en'}} : null,
    text: {
      primary: {content: step.text, actualLanguage: 'en'},
      secondary: step.secondary ? {content: step.secondary, actualLanguage: 'ja'} : null,
    },
  } : null;
  const lane = payload ? {laneId: 'main', isMain: true, payload} : null;
  const isCompleted = step.status === 'Completed';
  return {
    sessionId,
    presentationId: step.presentationId,
    status: step.status,
    timing: {phase: isCompleted ? 'idle' : 'holding', canClick: !isCompleted && !step.choice},
    payload: step.choice ? null : payload,
    activePresentations: !step.choice && lane ? [lane] : [],
    retainedPresentations: step.choice && lane ? [lane] : [],
    choice: step.choice,
    deliveryEvents: [],
    clockResetRequests: [],
    outputEvents: [],
    presentationEvents: [],
    diagnostics: [],
    pendingClockGates: [],
    evaluationRequests: [],
    hasPendingDisplayLifetime: false,
  };
}

let nextSession = 1;
export async function createKtoryWasm() {
  return {
    createSession() {
      const sessionId = 'mock-' + nextSession++;
      let index = 0;
      return {
        async start() {
          window.__mockMetrics.starts++;
          index = 0;
          return makeState(sessionId, index);
        },
        async click() {
          window.__mockMetrics.clicks++;
          if (index < STEPS.length - 1 && !STEPS[index].choice) index++;
          return makeState(sessionId, index);
        },
        async choice() {
          window.__mockMetrics.choices++;
          if (STEPS[index].choice && index < STEPS.length - 1) index++;
          return makeState(sessionId, index);
        },
        async tick() {
          return makeState(sessionId, index);
        },
        async printed() {
          return makeState(sessionId, index);
        },
        async setLanguage() {
          return makeState(sessionId, index);
        },
        async setSecondaryLanguage() {
          return makeState(sessionId, index);
        },
        async exportSnapshot() {
          return {snapshot: JSON.stringify({index})};
        },
        async restoreSnapshot(snapshot) {
          window.__mockMetrics.restores++;
          index = JSON.parse(snapshot).index;
          return makeState(sessionId, index);
        },
        dispose() {},
      };
    },
  };
}
`;

const manifestJson = JSON.stringify({
  schemaVersion: 1,
  projectId: 'player-browser-test',
  coreRevision: 'test',
  title: 'Ktory Browser Test',
  theme: 'dark',
  aspectRatio: '16:9',
  defaultLocale: 'en',
  locales: ['en', 'ja'],
  entry: './story/main.ktr',
  assetMap: {},
});

const routes = new Map([
  ['/', ['text/html', await readFile(new URL('index.html', playerDir))]],
  ['/manifest.json', ['application/json', manifestJson]],
  ['/story/main.ktr', ['text/plain', ': Placeholder']],
  ['/runtime/stage.css', ['text/css', await readFile(new URL('stage.css', playerDir))]],
  ['/runtime/player.css', ['text/css', await readFile(new URL('player.css', playerDir))]],
  ['/runtime/player-shell.js', ['text/javascript', await readFile(new URL('player-shell.js', playerDir))]],
  ['/runtime/stage-deliveries.js', ['text/javascript', await readFile(new URL('stage-deliveries.js', playerDir))]],
  ['/runtime/stage-view.js', ['text/javascript', await readFile(new URL('stage-view.js', playerDir))]],
  ['/runtime/stage-reducer.js', ['text/javascript', await readFile(new URL('stage-reducer.js', playerDir))]],
  ['/runtime/stage-renderer.js', ['text/javascript', await readFile(new URL('stage-renderer.js', playerDir))]],
  ['/runtime/stage-audio.js', ['text/javascript', await readFile(new URL('stage-audio.js', playerDir))]],
  ['/runtime/standard_tags.json', ['application/json', await readFile(new URL('standard_tags.json', playerDir))]],
  ['/runtime/ktory-wasm.js', ['text/javascript', mockWasmModule]],
]);

const parseRgb = value => {
  const match = value.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
  assert.ok(match, `Unexpected RGB value: ${value}`);
  return match.slice(1, 4).map(Number);
};
const contrastRatio = (a, b) => {
  const lum = rgb => {
    const [r, g, bl] = rgb.map(v => {
      const c = v / 255;
      return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [l1, l2] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (l1 + 0.05) / (l2 + 0.05);
};

const browser = await chromium.launch({channel: 'chrome'});
try {
  const page = await browser.newPage({viewport: {width: 1280, height: 720}, reducedMotion: 'no-preference'});
  const origin = 'http://127.0.0.1';
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.route('**/*', route => {
    const file = routes.get(new URL(route.request().url()).pathname);
    return file ? route.fulfill({contentType: file[0], body: file[1]}) : route.abort();
  });

  await page.goto(origin);
  await page.locator('#player').waitFor({state: 'visible'});
  await page.waitForFunction(() => document.getElementById('start')?.textContent === 'Start reading');

  // 1. Cover state: #advance hidden, localized Next label, #fullscreen unpressed.
  assert.equal(await page.locator('#advance').isHidden(), true);
  assert.equal(await page.locator('#advance').textContent(), 'Next');
  assert.equal(await page.locator('#fullscreen').getAttribute('aria-pressed'), 'false');

  // 2. Start reading and verify keyboard advance via Enter and Space on #advance.
  await page.locator('#start').click();
  await page.locator('#advance').waitFor({state: 'visible'});
  assert.equal(await page.locator('#body').textContent(), 'Opening line of the story.');

  await page.locator('#auto').focus();
  await page.locator('#advance').focus();
  await page.keyboard.press('Enter');
  await page.waitForFunction(() => document.getElementById('body')?.textContent === 'Second line after keyboard advance.');

  await page.locator('#advance').focus();
  await page.keyboard.press('Space');
  await page.waitForFunction(() => document.getElementById('body')?.textContent === 'Third line before the branch.');

  // 3. Space restores hidden UI without advancing dialogue.
  await page.locator('#player').click({position: {x: 10, y: 10}, button: 'right'});
  assert.equal(await page.evaluate(() => document.getElementById('player').classList.contains('ui-hidden')), true);
  const clicksBeforeRestoreUi = await page.evaluate(() => window.__mockMetrics.clicks);
  await page.keyboard.press('Space');
  assert.equal(await page.evaluate(() => document.getElementById('player').classList.contains('ui-hidden')), false);
  assert.equal(await page.locator('#body').textContent(), 'Third line before the branch.');
  assert.equal(await page.evaluate(() => window.__mockMetrics.clicks), clicksBeforeRestoreUi);

  // 4. Modifier guards for l and h shortcuts.
  for (const mod of ['Control', 'Meta', 'Alt']) {
    await page.keyboard.press(`${mod}+l`);
    assert.equal(await page.locator('#panel').isHidden(), true, `${mod}+l must not open History`);
    await page.keyboard.press(`${mod}+h`);
    assert.equal(await page.evaluate(() => document.getElementById('player').classList.contains('ui-hidden')), false,
      `${mod}+h must not hide UI`);
  }
  await page.keyboard.press('l');
  await page.locator('#panel').waitFor({state: 'visible'});
  assert.equal(await page.locator('#history').isHidden(), false);
  await page.keyboard.press('Escape');
  await page.locator('#panel').waitFor({state: 'hidden'});

  // 5. Shortcut preference persists across reload.
  await page.locator('[data-panel="settings"]').click();
  await page.locator('#settings').waitFor({state: 'visible'});
  const shortcutCheckbox = page.locator('#settings label', {hasText: 'Single-key shortcuts'}).locator('input[type="checkbox"]');
  assert.equal(await shortcutCheckbox.isChecked(), true);
  await shortcutCheckbox.uncheck();
  assert.equal(await shortcutCheckbox.isChecked(), false);
  await page.locator('#close-panel').click();

  await page.keyboard.press('l');
  assert.equal(await page.locator('#panel').isHidden(), true, 'l must be disabled when shortcuts preference is off');
  await page.keyboard.press('h');
  assert.equal(await page.evaluate(() => document.getElementById('player').classList.contains('ui-hidden')), false,
    'h must be disabled when shortcuts preference is off');

  await page.reload();
  await page.locator('#start').waitFor({state: 'visible'});
  await page.locator('#start').click();
  await page.locator('#advance').waitFor({state: 'visible'});
  await page.locator('[data-panel="settings"]').click();
  const reloadedCheckbox = page.locator('#settings label', {hasText: 'Single-key shortcuts'}).locator('input[type="checkbox"]');
  assert.equal(await reloadedCheckbox.isChecked(), false, 'shortcut preference must persist across reload');
  await page.locator('#close-panel').click();
  await page.keyboard.press('l');
  assert.equal(await page.locator('#panel').isHidden(), true, 'l must stay disabled after reload');
  await page.locator('[data-panel="settings"]').click();
  await reloadedCheckbox.check();
  await page.locator('#close-panel').click();

  // 6. Fullscreen state synchronization via fullscreenchange.
  await page.evaluate(() => {
    let active = null;
    Object.defineProperty(document, 'fullscreenElement', {configurable: true, get: () => active});
    document.getElementById('player').requestFullscreen = async () => {
      active = document.getElementById('player');
      document.dispatchEvent(new Event('fullscreenchange'));
    };
    document.exitFullscreen = async () => {
      active = null;
      document.dispatchEvent(new Event('fullscreenchange'));
    };
  });
  await page.locator('#fullscreen').click();
  assert.equal(await page.locator('#fullscreen').getAttribute('aria-pressed'), 'true');
  await page.locator('#fullscreen').click();
  assert.equal(await page.locator('#fullscreen').getAttribute('aria-pressed'), 'false');

  // 7. Choices: Auto advances into choice, Skip clears, #advance hides, Auto stays paused at choice.
  await page.locator('#advance').click();
  await page.waitForFunction(() => document.getElementById('body')?.textContent === 'Second line after keyboard advance.');
  await page.locator('#advance').click();
  await page.waitForFunction(() => document.getElementById('body')?.textContent === 'Third line before the branch.');

  await page.locator('#auto').click();
  await page.locator('#skip').click();
  assert.equal(await page.locator('#auto').getAttribute('aria-pressed'), 'true');
  assert.equal(await page.locator('#skip').getAttribute('aria-pressed'), 'true');

  await page.locator('#choices button').first().waitFor({state: 'visible'});
  assert.equal(await page.locator('#advance').isHidden(), true, '#advance must hide at choices');
  assert.equal(await page.locator('#skip').getAttribute('aria-pressed'), 'false', 'Skip must clear at choices');
  await page.locator('#skip').click();
  assert.equal(await page.locator('#skip').getAttribute('aria-pressed'), 'false', 'Skip must stay off at choices');
  assert.equal(await page.locator('#auto').getAttribute('aria-pressed'), 'true', 'Auto remains enabled while paused at choice');

  const clicksAtChoice = await page.evaluate(() => window.__mockMetrics.clicks);
  await page.waitForTimeout(900);
  assert.equal(await page.locator('#choices button').count(), 2, 'Auto must stay paused at choices');
  assert.equal(await page.evaluate(() => window.__mockMetrics.clicks), clicksAtChoice);

  // Check both themes at 320 CSS px and 200% text size while choices and caption are visible, then on dialogue with #advance.
  await page.locator('#choices button').first().click();
  await page.waitForFunction(() => document.getElementById('body')?.textContent === 'You picked the lantern path.');
  await page.locator('#advance').waitFor({state: 'visible'});

  // Pause Auto while saving slot 1 for restore verification.
  await page.locator('#auto').click();
  assert.equal(await page.locator('#auto').getAttribute('aria-pressed'), 'false');
  await page.locator('#controls [data-panel="saves"]').click();
  await page.locator('#saves .save-row').nth(1).locator('button', {hasText: 'Save'}).click();
  await page.locator('#close-panel').click();

  // 8. Completion: Auto advances to Completed -> clears & disables both Auto and Skip, hides #advance.
  await page.locator('#auto').click();
  assert.equal(await page.locator('#auto').getAttribute('aria-pressed'), 'true');
  await page.waitForFunction(() => document.getElementById('body')?.textContent === 'End');

  assert.equal(await page.locator('#advance').isHidden(), true, '#advance must hide at completion');
  assert.equal(await page.locator('#auto').getAttribute('aria-pressed'), 'false', 'Auto must clear at completion');
  assert.equal(await page.locator('#skip').getAttribute('aria-pressed'), 'false', 'Skip must clear at completion');
  assert.equal(await page.locator('#auto').isDisabled(), true, 'Auto must be disabled at completion');
  assert.equal(await page.locator('#skip').isDisabled(), true, 'Skip must be disabled at completion');

  // Even programmatic clicks/onclick at completion must not set aria-pressed back to true.
  await page.evaluate(() => {
    document.getElementById('auto').onclick?.();
    document.getElementById('skip').onclick?.();
  });
  assert.equal(await page.locator('#auto').getAttribute('aria-pressed'), 'false');
  assert.equal(await page.locator('#skip').getAttribute('aria-pressed'), 'false');

  // 9. Restore active save restores Auto/Skip availability and #advance visibility.
  await page.locator('#controls [data-panel="saves"]').click();
  await page.locator('#saves .save-row').nth(1).locator('button', {hasText: 'Load'}).click();
  await page.waitForFunction(() => document.getElementById('body')?.textContent === 'You picked the lantern path.');
  assert.equal(await page.locator('#auto').isDisabled(), false, 'Auto must re-enable on save restore');
  assert.equal(await page.locator('#skip').isDisabled(), false, 'Skip must re-enable on save restore');
  assert.equal(await page.locator('#auto').getAttribute('aria-pressed'), 'false');
  assert.equal(await page.locator('#skip').getAttribute('aria-pressed'), 'false');
  assert.equal(await page.locator('#advance').isHidden(), false, '#advance must reappear on active save restore');

  // Verify Skip advancing to completion also clears and disables both, then restart restores availability.
  await page.locator('#skip').click();
  assert.equal(await page.locator('#skip').getAttribute('aria-pressed'), 'true');
  await page.waitForFunction(() => document.getElementById('body')?.textContent === 'End');
  assert.equal(await page.locator('#skip').getAttribute('aria-pressed'), 'false');
  assert.equal(await page.locator('#skip').isDisabled(), true);
  assert.equal(await page.locator('#auto').isDisabled(), true);

  await page.reload();
  await page.locator('#start').waitFor({state: 'visible'});
  await page.locator('#start').click();
  await page.locator('#advance').waitFor({state: 'visible'});
  assert.equal(await page.locator('#auto').isDisabled(), false, 'Auto must be enabled after restart');
  assert.equal(await page.locator('#skip').isDisabled(), false, 'Skip must be enabled after restart');
  assert.equal(await page.locator('#auto').getAttribute('aria-pressed'), 'false');
  assert.equal(await page.locator('#skip').getAttribute('aria-pressed'), 'false');

  // 10. Check both themes (dark and warm-paper) at desktop, 320 CSS px, and 200% text size.
  for (const theme of ['dark', 'warm-paper']) {
    await page.setViewportSize({width: 1280, height: 720});
    await page.evaluate(name => {
      if (name === 'dark') delete document.body.dataset.theme;
      else document.body.dataset.theme = name;
      document.documentElement.style.fontSize = '16px';
    }, theme);

    await page.locator('#advance').focus();
    await page.keyboard.press('Tab');
    await page.keyboard.press('Shift+Tab');

    const baseMetrics = await page.evaluate(() => {
      const adv = document.getElementById('advance');
      const cs = getComputedStyle(adv);
      const captionCs = getComputedStyle(document.getElementById('caption'));
      const rect = adv.getBoundingClientRect();
      return {
        advanceFont: parseFloat(cs.fontSize),
        captionFont: parseFloat(captionCs.fontSize),
        color: cs.color,
        bg: cs.backgroundColor,
        border: cs.borderTopColor,
        outlineWidth: cs.outlineWidth,
        outlineOffset: cs.outlineOffset,
        outlineColor: cs.outlineColor,
        boxShadow: cs.boxShadow,
        w: rect.width,
        h: rect.height,
      };
    });
    const surface = parseRgb(baseMetrics.bg);
    assert.ok(contrastRatio(parseRgb(baseMetrics.color), surface) >= 4.5, `${theme} #advance text contrast`);
    assert.ok(contrastRatio(parseRgb(baseMetrics.border), surface) >= 3.0, `${theme} #advance border contrast`);
    assert.ok(contrastRatio(parseRgb(baseMetrics.outlineColor), surface) >= 3.0, `${theme} #advance focus outline contrast`);
    assert.equal(baseMetrics.outlineWidth, '2px');
    assert.equal(baseMetrics.outlineOffset, '2px');
    assert.notEqual(baseMetrics.boxShadow, 'none');
    assert.ok(baseMetrics.w >= 24 && baseMetrics.h >= 24, `${theme} #advance target size >= 24x24`);

    // 200% text size on desktop: #advance must scale rather than capping at 14px.
    await page.evaluate(() => { document.documentElement.style.fontSize = '32px'; });
    const scaledDesktop = await page.evaluate(() => ({
      advanceFont: parseFloat(getComputedStyle(document.getElementById('advance')).fontSize),
      captionFont: parseFloat(getComputedStyle(document.getElementById('caption')).fontSize),
    }));
    assert.ok(scaledDesktop.advanceFont > baseMetrics.advanceFont * 1.5 && scaledDesktop.advanceFont > 20,
      `${theme} #advance must inherit scalable typography (${baseMetrics.advanceFont} -> ${scaledDesktop.advanceFont})`);
    assert.ok(scaledDesktop.captionFont > baseMetrics.captionFont * 1.5,
      `${theme} #caption must scale at 200% (${baseMetrics.captionFont} -> ${scaledDesktop.captionFont})`);

    // 320 CSS px at both 100% and 200% text size.
    await page.setViewportSize({width: 320, height: 640});
    for (const rootPx of ['16px', '32px']) {
      await page.evaluate(size => { document.documentElement.style.fontSize = size; }, rootPx);
      const narrow = await page.evaluate(() => {
        const world = document.querySelector('[data-stage="world"]').getBoundingClientRect();
        const caption = document.getElementById('caption').getBoundingClientRect();
        const controls = document.getElementById('controls').getBoundingClientRect();
        const advance = document.getElementById('advance').getBoundingClientRect();
        return {
          scrollWidth: document.documentElement.scrollWidth,
          worldBottom: world.bottom,
          captionTop: caption.top,
          captionBottom: caption.bottom,
          controlsTop: controls.top,
          advanceRight: advance.right,
          advanceW: advance.width,
          advanceH: advance.height,
          advanceFont: parseFloat(getComputedStyle(document.getElementById('advance')).fontSize),
        };
      });
      assert.ok(narrow.scrollWidth <= 320, `${theme} horizontal overflow at 320px (${rootPx}): ${narrow.scrollWidth}`);
      assert.ok(narrow.worldBottom <= narrow.captionTop + 1, `${theme} stage overlaps caption at 320px (${rootPx})`);
      assert.ok(narrow.captionBottom <= narrow.controlsTop + 1, `${theme} caption overlaps controls at 320px (${rootPx})`);
      assert.ok(narrow.advanceRight <= 320, `${theme} #advance overflows 320px (${rootPx})`);
      assert.ok(narrow.advanceW >= 24 && narrow.advanceH >= 24, `${theme} #advance target size at 320px (${rootPx})`);
      if (rootPx === '32px') {
        assert.ok(narrow.advanceFont >= 28, `${theme} #advance font at 320px 200% should scale (${narrow.advanceFont})`);
      }
    }
  }

  assert.deepEqual(errors, []);
  console.log('Player shell keyboard advance, shortcuts, fullscreen, choices, completion, restore, and responsive theme checks passed in Chrome.');
} finally {
  await browser.close();
}
