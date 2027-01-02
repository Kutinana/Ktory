import {stageAudio} from './web-stage/stage-audio.js';
import {stageDeliveries} from './web-stage/stage-deliveries.js';
import {initialStage, reduceStage, stageAssets, stageTags} from './web-stage/stage-reducer.js';
import {stageRenderer} from './web-stage/stage-renderer.js';
import {mountStage} from './web-stage/stage-view.js';

const directories = {
  background: ['backgrounds'], portrait: ['portraits'], cg: ['cg', 'backgrounds'],
  music: ['audio', 'bgm'], ambience: ['audio', 'ambience', 'bgm'], voice: ['audio', 'voice'], sound: ['audio', 'se'],
};
const images = ['.webp', '.png', '.jpg', '.jpeg'];
const sounds = ['.mp3', '.ogg', '.m4a', '.wav', '.aac', '.flac'];

export function readerAssetCandidates(kind, id, base = document.baseURI) {
  if (!id || !directories[kind]) return [];
  if (/^(?:https?:\/\/|\/|\.\.?\/)/i.test(id)) return [new URL(id, base).href];
  const supported = ['background', 'portrait', 'cg'].includes(kind) ? images : sounds;
  const extensions = supported.some(ext => id.toLowerCase().endsWith(ext)) ? [''] : supported;
  const paths = directories[kind].some(folder => id.startsWith(folder + '/')) ? [id] :
    directories[kind].map(folder => folder + '/' + id);
  return paths.flatMap(path => extensions.map(ext => new URL(path + ext, base).href));
}

export async function createReaderStage(root, dialogue, report) {
  const response = await fetch(new URL('./web-stage/standard_tags.json', import.meta.url));
  if (!response.ok) throw new Error(`Stage tags could not be loaded (HTTP ${response.status}).`);
  const normalize = stageTags(await response.json(), report);
  mountStage(root, dialogue);
  const assets = stageAssets(readerAssetCandidates, report);
  const renderer = stageRenderer(root, assets, report);
  const audio = stageAudio(assets, report);
  let stage = initialStage();
  let previous;
  let lastSequence = -1;
  let holdUntil = 0;

  function render(animations) {
    renderer.render(stage, animations);
    audio.set('bgm', stage.bgm);
    audio.set('ambience', stage.ambience);
  }
  function receive(snapshot, refresh) {
    if (!snapshot.sessionId || snapshot === previous) return;
    const sameSession = previous?.sessionId === snapshot.sessionId;
    if (!sameSession) lastSequence = -1;
    const deliveries = snapshot.deliveryEvents ? stageDeliveries(snapshot, lastSequence) :
      fallbackDeliveries(previous, snapshot, refresh);
    for (const {event, tags, line, isMain, reset, continuing} of deliveries) {
      if (reset) {
        if (reset.sourceName === 'music.position') audio.resetClock();
        continue;
      }
      const payload = event?.payload;
      const isDirective = payload?.stepType === 1 || payload?.stepType === 'Directive';
      const dialogue = Boolean(payload) && !isDirective && isMain;
      if (dialogue && !continuing) audio.stopVoice();
      const effect = reduceStage(stage, (tags ?? []).map(tag => normalize(tag, line)).filter(Boolean), {
        dialogue, continuing, directive: isDirective && isMain, choice: Boolean(event?.choice),
        speakerId: payload?.speakerId, speaker: Boolean(payload?.speaker), report,
      });
      render(effect.animations);
      if (effect.hold && !matchMedia('(prefers-reduced-motion: reduce)').matches) {
        holdUntil = Math.max(holdUntil, performance.now() + effect.hold * 1000);
      }
      for (const shot of effect.shots) {
        renderer.shot(shot);
        audio.shot(shot);
      }
    }
    for (const event of snapshot.outputEvents ?? []) {
      if (event.sessionId === snapshot.sessionId) lastSequence = Math.max(lastSequence, event.sequence);
    }
    previous = snapshot;
  }
  function reset(seconds = 0) {
    holdUntil = 0;
    if (!seconds) {
      previous = undefined;
      lastSequence = -1;
    }
    renderer.finish();
    stage = initialStage();
    audio.stopMusic(seconds);
    audio.stopShots();
    render();
    renderer.finish();
  }
  return {receive, reset, unlock: audio.unlock, time: () => audio.time('bgm'),
    holdRemaining: () => Math.max(0, (holdUntil - performance.now()) / 1000),
    finish() { renderer.finish(); holdUntil = 0; }};
}

function fallbackDeliveries(previous, snapshot, refresh) {
  if (refresh || (previous?.sessionId === snapshot.sessionId && previous.presentationId === snapshot.presentationId)) return [];
  const beat = snapshot.payload ?? snapshot.choice;
  return beat ? [{event: snapshot, tags: beat.tags, line: beat.lineNumber, isMain: true}] : [];
}
