import assert from 'node:assert/strict';
import {readFile} from 'node:fs/promises';
import {chromium} from 'playwright-core';

const player = new URL('../../packages/ktory-web-player/', import.meta.url);
const files = new Map([
  ['/', ['text/html', (await readFile(new URL('index.html', player), 'utf8'))
    .replace(/<script>[\s\S]*?<\/script>/, '<link rel="stylesheet" href="/stage.css"><link rel="stylesheet" href="/player.css">')]],
  ['/stage.css', ['text/css', await readFile(new URL('stage.css', player))]],
  ['/stage-view.js', ['text/javascript', await readFile(new URL('stage-view.js', player))]],
  ['/player.css', ['text/css', await readFile(new URL('player.css', player))]],
  ['/stage-renderer.js', ['text/javascript', await readFile(new URL('stage-renderer.js', player))]],
  ['/stage-reducer.js', ['text/javascript', await readFile(new URL('stage-reducer.js', player))]],
]);
for (const [name, fill] of Object.entries({old: 'blue', next: 'lime', actor: 'red'})) {
  files.set('/' + name + '.svg', ['image/svg+xml',
    `<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100"><rect width="100" height="100" fill="${fill}"/></svg>`]);
}

const browser = await chromium.launch({channel: 'chrome'});
try {
  const page = await browser.newPage({viewport: {width: 800, height: 600}, reducedMotion: 'no-preference'});
  const origin = 'http://127.0.0.1';
  const errors = [];
  page.on('pageerror', error => errors.push(error.message));
  await page.route('**/*', route => {
    const file = files.get(new URL(route.request().url()).pathname);
    return file ? route.fulfill({contentType: file[0], body: file[1]}) : route.abort();
  });
  await page.goto(origin);
  await page.evaluate(async () => {
    const [{stageRenderer}, {initialStage}, {mountStage}] = await Promise.all([import('/stage-renderer.js'), import('/stage-reducer.js'), import('/stage-view.js')]);
    const root = document.getElementById('player');
    mountStage(root, document.getElementById('dialogue'));
    root.hidden = false;
    document.getElementById('cover').hidden = true;
    document.getElementById('controls').hidden = true;
    const assets = {
      candidates: (_, id) => id ? [id + '.svg'] : [],
      portrait: item => item.id + '.svg',
    };
    const renderer = stageRenderer(root, assets, () => {});
    const part = name => root.querySelector('[data-stage="' + name + '"]');
    const stage = initialStage();
    stage.portraits.left = {id: 'actor', x: 0, y: 0, scale: 100};
    window.fixture = {root, stage, part, renderer};
  });

  for (const [layer, color] of [['bg', 'black'], ['cg', 'white']]) {
    const frames = await page.evaluate(async ({layer, color}) => {
      const {root, stage, part, renderer} = window.fixture;
      stage[layer] = {id: 'old', seconds: 0};
      renderer.render(stage);
      renderer.finish();
      await Promise.resolve();
      stage[layer] = {id: 'next', transition: color, seconds: 1};
      stage.portraits.left = {...stage.portraits.left, x: 10};
      renderer.render(stage);
      const animations = root.getAnimations({subtree: true});
      for (const animation of animations) animation.pause();
      await Promise.all(Array.from(part(layer).querySelectorAll('img'), image => image.decode()));
      const curtain = part(layer + '-curtain');
      const opacity = element => Number(getComputedStyle(element).opacity);
      const pictureOpacity = part => Array.from(part.querySelectorAll('img'), opacity);
      return [250, 500, 750].map(time => {
        for (const animation of animations) animation.currentTime = time;
        return {
          images: pictureOpacity(part(layer)),
          portraits: pictureOpacity(part('left')),
          curtain: opacity(curtain),
          aboveScene: curtain.parentElement === root &&
            Boolean(part('world').compareDocumentPosition(curtain) & Node.DOCUMENT_POSITION_FOLLOWING),
          belowDialogue: Boolean(curtain.compareDocumentPosition(part('dialogue')) & Node.DOCUMENT_POSITION_FOLLOWING),
        };
      });
    }, {layer, color});
    assert.deepEqual(frames.map(frame => frame.images), [[1, 0], [0, 1], [0, 1]]);
    assert.deepEqual(frames.map(frame => frame.curtain), [.5, 1, .5]);
    assert.ok(frames.every(frame => frame.aboveScene && frame.belowDialogue));
    if (layer === 'bg') assert.deepEqual(frames.map(frame => frame.portraits), [[1, 0], [0, 1], [0, 1]]);
    await page.evaluate(() => window.fixture.renderer.finish());
  }

  const simultaneous = await page.evaluate(async () => {
    const {root, stage, part, renderer} = window.fixture;
    stage.bg = {id: 'old', seconds: 0};
    stage.cg = {id: 'old', seconds: 0};
    renderer.render(stage);
    stage.bg = {id: 'next', transition: 'black', seconds: 1};
    stage.cg = {id: 'next', transition: 'white', seconds: 2};
    renderer.render(stage);
    for (const animation of root.getAnimations({subtree: true})) {
      animation.pause();
      animation.currentTime = 500;
    }
    const opacities = layer => Array.from(part(layer).querySelectorAll('img'), image => Number(getComputedStyle(image).opacity));
    const result = [opacities('bg'), opacities('cg')];
    renderer.finish();
    await Promise.resolve();
    return result;
  });
  assert.deepEqual(simultaneous, [[0, 1], [1, 0]]);

  const skipped = await page.evaluate(async () => {
    const {root, stage, part, renderer} = window.fixture;
    stage.cg = {id: '', seconds: 0};
    renderer.render(stage);
    renderer.finish();
    await Promise.resolve();
    getComputedStyle(part('dialogue')).opacity;
    stage.camera = {scale: 125, seconds: 2, x: 50, y: 50};
    stage.tint = {opacity: .6, seconds: 2, color: 'red'};
    stage.mask = {opacity: 1, seconds: 2, color: 'black'};
    stage.hidden = true;
    stage.uiSeconds = 2;
    stage.portraits.left = {...stage.portraits.left, x: 20, scale: 80};
    renderer.render(stage);
    const transitions = root.getAnimations({subtree: true}).filter(animation => 'transitionProperty' in animation);
    renderer.finish();
    const style = name => getComputedStyle(part(name));
    const portrait = part('left').querySelector('img');
    const scene = part('camera').getBoundingClientRect();
    return {properties: transitions.map(animation => animation.transitionProperty),
      values: [style('camera').transform, style('tint').opacity, style('mask').opacity, style('dialogue').opacity],
      portraitFraction: Number.parseFloat(getComputedStyle(portrait).left) / (scene.width / 1.25)};
  });
  for (const property of ['left', 'height', 'transform', 'opacity']) assert.ok(skipped.properties.includes(property));
  assert.deepEqual(skipped.values, ['matrix(1.25, 0, 0, 1.25, 0, 0)', '0.6', '1', '0']);
  assert.ok(Math.abs(skipped.portraitFraction - .42) < .001);

  const exit = await page.evaluate(() => {
    const {stage, part, renderer} = window.fixture;
    stage.portraits = {};
    stage.portraitExit = {left: 1.75};
    renderer.render(stage);
    return part('left').querySelector('img').getAnimations().map(animation => animation.effect.getTiming().duration);
  });
  assert.ok(exit.includes(1750));

  const tags = JSON.parse(await readFile(new URL('standard_tags.json', player), 'utf8'));
  const presets = await page.evaluate(async definitions => {
    const {root, stage, part, renderer} = window.fixture;
    const {stageTags, reduceStage} = await import('/stage-reducer.js');
    const normalize = stageTags(definitions, (...args) => { throw Error(args.join(' ')); });
    const tag = (name, namedArgs = {}, ...positionalArgs) => ({name, namedArgs, positionalArgs});
    function present(context, ...tags) {
      const {animations} = reduceStage(stage, tags.map(t => normalize(t, 3)), context);
      renderer.render(stage, animations);
    }
    const directive = {directive: true};
    renderer.finish();
    await Promise.resolve();
    present(directive,
      tag('portraitEnter', {id: 'actor', animation: tag('fade', {seconds: 1, from: .2, to: .8})}, 'actor'),
      tag('portraitEnter', {id: 'old', side: 'right', animation: tag('jump', {seconds: 1, from: 'right'})}, 'other'),
      tag('showUi', {animation: tag('scale', {seconds: 1, from: .6, to: 1.2})}));
    const [left, right, ui] = ['left', 'right', 'dialogue'].map(part);
    const motions = [left, right, ui].map(el => el.getAnimations().find(a => !('transitionProperty' in a)));
    for (const motion of motions) { motion.pause(); motion.currentTime = 500; }
    present({dialogue: true, speakerId: 'actor'}, tag('portrait', {id: 'actor'}));
    const halfway = {
      opacity: Number(getComputedStyle(left).opacity), scale: Number(getComputedStyle(ui).scale),
      offset: getComputedStyle(right).translate.split(' ').map((s, i) => parseFloat(s) / (i ? root.clientHeight : root.clientWidth)),
      continued: motions.every(a => a.playState === 'paused'),
    };
    renderer.finish();
    await Promise.resolve();
    const end = [Number(getComputedStyle(left).opacity), Number(getComputedStyle(ui).scale)];
    const dimmed = right.querySelector('img').style.filter;
    present({dialogue: true});
    const narration = [left, right].map(el => el.querySelector('img').style.filter);
    present(directive, tag('portraitExit', {animation: tag('slide', {seconds: 1, to: 'left'})}, 'actor'));
    const leaving = left.getAnimations().find(a => !('transitionProperty' in a));
    leaving.pause();
    leaving.currentTime = 500;
    const slide = parseFloat(getComputedStyle(left).translate) / root.clientWidth;
    renderer.finish();
    await Promise.resolve();
    const removed = !left.querySelector('img');
    present(directive, tag('portraitExit', {animation: 'instant'}));
    return {halfway, end, dimmed, narration, slide, removed, instant: !right.querySelector('img')};
  }, tags);
  assert.equal(presets.halfway.continued, true);
  assert.equal(presets.halfway.opacity, .5);
  assert.ok(Math.abs(presets.halfway.scale - .9) < .001);
  assert.deepEqual(presets.halfway.offset, [.06, -.04]);
  assert.deepEqual(presets.end, [.8, 1.2]);
  assert.equal(presets.dimmed, 'brightness(0.8)');
  assert.deepEqual(presets.narration, ['brightness(0.8)', 'brightness(0.8)']);
  assert.equal(presets.slide, -.06);
  assert.equal(presets.removed && presets.instant, true);

  await page.emulateMedia({reducedMotion: 'reduce'});
  const reduced = await page.evaluate(async definitions => {
    const {root, stage, part, renderer} = window.fixture;
    const {stageTags, reduceStage, initialStage} = await import('/stage-reducer.js');
    const normalize = stageTags(definitions, () => {});
    const fx = normalize({name: 'portraitEnter', namedArgs: {speaker: 'actor', id: 'actor', animation: {
      name: 'scale', positionalArgs: [], namedArgs: {from: .6, to: 1.2},
    }}}, 1);
    const {animations} = reduceStage(stage, [fx], {directive: true});
    renderer.render(stage, animations);
    const result = [root.getAnimations({subtree: true}).length, part('left').querySelector('img').style.height];
    Object.assign(stage, initialStage(), {uiScale: 1, uiOpacity: 1});
    renderer.render(stage);
    return result;
  }, tags);
  assert.deepEqual(reduced, [0, '192%']);
  await page.emulateMedia({reducedMotion: 'no-preference'});

  // Verify WCAG 2.2 AA contrast, focus/pressed states, target sizes, 320px reflow, and 200% text resize.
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

  await page.evaluate(() => {
    const {stage, renderer} = window.fixture;
    stage.hidden = false;
    renderer.render(stage);
    renderer.finish();
    document.getElementById('controls').hidden = false;
    document.getElementById('speaker').textContent = 'Elena';
    document.getElementById('body').textContent = 'Dialogue line for layout and contrast checks.';
    document.getElementById('secondary').textContent = 'Secondary caption line.';
    for (const el of document.querySelectorAll('[data-label]')) el.textContent = el.dataset.label;
    const choices = document.getElementById('choices');
    const choice = document.createElement('button');
    choice.type = 'button';
    choice.textContent = 'Choice option';
    const sec = document.createElement('div');
    sec.className = 'secondary';
    sec.textContent = 'Choice secondary';
    choice.append(sec);
    choices.replaceChildren(choice);
    document.getElementById('auto').setAttribute('aria-pressed', 'true');
    document.getElementById('diagnostics').hidden = false;
  });

  for (const theme of ['dark', 'warm-paper']) {
    await page.setViewportSize({width: 1280, height: 720});
    await page.evaluate(name => {
      if (name === 'dark') delete document.body.dataset.theme;
      else document.body.dataset.theme = name;
      document.documentElement.style.fontSize = '';
    }, theme);
    await page.focus('#choices button');
    await page.keyboard.press('Tab');
    await page.keyboard.press('Shift+Tab');
    const a11y = await page.evaluate(() => {
      const cs = sel => getComputedStyle(document.querySelector(sel));
      const choice = cs('#choices button');
      const choiceSec = cs('#choices .secondary');
      const auto = cs('#auto');
      const skip = cs('#skip');
      const diag = cs('#diagnostics');
      return {
        choiceColor: choice.color,
        choiceBg: choice.backgroundColor,
        choiceBorder: choice.borderTopColor,
        outlineWidth: choice.outlineWidth,
        outlineOffset: choice.outlineOffset,
        outlineColor: choice.outlineColor,
        boxShadow: choice.boxShadow,
        choiceSecColor: choiceSec.color,
        autoColor: auto.color,
        autoBg: auto.backgroundColor,
        autoWeight: Number(auto.fontWeight),
        autoDeco: auto.textDecorationLine,
        skipBg: skip.backgroundColor,
        diagColor: diag.color,
        diagBg: diag.backgroundColor,
      };
    });
    const surface = parseRgb(a11y.choiceBg);
    assert.ok(contrastRatio(parseRgb(a11y.choiceColor), surface) >= 4.5, `${theme} choice text contrast`);
    assert.ok(contrastRatio(parseRgb(a11y.choiceSecColor), surface) >= 4.5, `${theme} .secondary contrast`);
    assert.ok(contrastRatio(parseRgb(a11y.choiceBorder), surface) >= 3.0, `${theme} border contrast`);
    assert.ok(contrastRatio(parseRgb(a11y.outlineColor), surface) >= 3.0, `${theme} focus outline contrast`);
    assert.equal(a11y.outlineWidth, '2px');
    assert.equal(a11y.outlineOffset, '2px');
    assert.notEqual(a11y.boxShadow, 'none');
    assert.ok(contrastRatio(parseRgb(a11y.autoColor), parseRgb(a11y.autoBg)) >= 4.5, `${theme} pressed text contrast`);
    assert.ok(contrastRatio(parseRgb(a11y.autoBg), parseRgb(a11y.skipBg)) >= 3.0, `${theme} pressed state contrast`);
    assert.ok(a11y.autoWeight >= 700 && a11y.autoDeco.includes('underline'), `${theme} pressed non-color cue`);
    assert.ok(contrastRatio(parseRgb(a11y.diagColor), parseRgb(a11y.diagBg)) >= 4.5, `${theme} diagnostics contrast`);
  }

  // Target sizes >= 24x24 at small stage height and 320px reflow without overlap or horizontal scroll.
  await page.setViewportSize({width: 800, height: 450});
  const desktopTargets = await page.evaluate(() =>
    Array.from(document.querySelectorAll('#controls button, #choices button'), el => {
      const r = el.getBoundingClientRect();
      return {w: r.width, h: r.height};
    }));
  assert.ok(desktopTargets.every(t => t.w >= 24 && t.h >= 24), 'Target sizes must be >= 24x24px');

  await page.setViewportSize({width: 320, height: 640});
  const reflow = await page.evaluate(() => {
    const world = document.querySelector('[data-stage="world"]').getBoundingClientRect();
    const caption = document.getElementById('caption').getBoundingClientRect();
    const controls = document.getElementById('controls').getBoundingClientRect();
    return {
      scrollWidth: document.documentElement.scrollWidth,
      worldBottom: world.bottom,
      captionTop: caption.top,
      captionBottom: caption.bottom,
      controlsTop: controls.top,
    };
  });
  assert.ok(reflow.scrollWidth <= 320, `Horizontal scroll at 320px: ${reflow.scrollWidth}`);
  assert.ok(reflow.worldBottom <= reflow.captionTop + 1, 'Stage must not overlap caption at 320px');
  assert.ok(reflow.captionBottom <= reflow.controlsTop + 1, 'Caption must not overlap controls at 320px');

  // 200% root font scaling
  await page.setViewportSize({width: 1280, height: 720});
  const baseFont = await page.evaluate(() => {
    document.documentElement.style.fontSize = '16px';
    return parseFloat(getComputedStyle(document.getElementById('caption')).fontSize);
  });
  const scaledFont = await page.evaluate(() => {
    document.documentElement.style.fontSize = '32px';
    return parseFloat(getComputedStyle(document.getElementById('caption')).fontSize);
  });
  assert.ok(scaledFont > baseFont * 1.5, `Caption text must scale with root font size (${baseFont} -> ${scaledFont})`);

  assert.deepEqual(errors, []);
  console.log('Black and white curtain timing, scene layers, CSS transition skipping, portrait exit and WCAG 2.2 AA checks passed in Chrome.');
} finally {
  await browser.close();
}
