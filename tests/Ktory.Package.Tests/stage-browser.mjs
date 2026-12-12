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
  assert.deepEqual(errors, []);
  console.log('Black and white curtain timing, scene layers, CSS transition skipping and portrait exit passed in Chrome.');
} finally {
  await browser.close();
}
