const styles = new Set(['b', 'i', 's', 'ruby']);
const entities = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#039;' };

export function escapeHtml(text) {
  if (!text) return '';
  return String(text).replace(/[&<>"']/g, character => entities[character]);
}

function argument(tag, name) {
  return tag.positionalArgs?.[0] ?? Object.entries(tag.namedArgs ?? {})
    .find(([key]) => key.toLowerCase() === name)?.[1];
}

// Keep native markup intact where the host already supports it. Literal text,
// annotation data and text shown in names or choices are always escaped.
export function inlinePresentation(value, fallback = '', rich = false) {
  // The core removes live modifiers. Any spelling left in text is literal,
  // including escaped closing tags that browsers would otherwise hide.
  const renderText = text => rich
    ? text.replace(/<(?=\/?\.[_\p{L}])/gu, '&lt;')
    : escapeHtml(text);
  if (!Array.isArray(value?.segments)) {
    return { html: renderText(value?.content ?? fallback), parts: [], hasTags: false, waitSeconds: 0 };
  }
  const parts = [];
  const ruby = [];
  let waitSeconds = 0;
  let hasTags = false;
  for (const segment of value.segments) {
    if (segment.kind === 'tag') {
      hasTags = true;
      if (segment.name === 'wait') {
        const seconds = argument(segment, 'seconds');
        if (Number.isFinite(seconds) && seconds >= 0) {
          parts.push(seconds);
          waitSeconds += seconds;
        }
      } else if (styles.has(segment.name)) {
        parts.push({ markup: `<${segment.name}>` });
        if (segment.name === 'ruby') ruby.push(escapeHtml(argument(segment, 'text')));
      }
    } else if (segment.kind === 'endTag') {
      if (!styles.has(segment.name)) continue;
      parts.push({ markup: segment.name === 'ruby'
        ? `<rt>${ruby.pop() ?? ''}</rt></ruby>`
        : `</${segment.name}>` });
    } else if (segment.isLiteral) {
      parts.push({ markup: '<span class="ktory-literal">' }, escapeHtml(segment.content), { markup: '</span>' });
    } else {
      parts.push(renderText(segment.content));
    }
  }
  const html = parts.map(part => {
    if (typeof part === 'number') return '';
    return typeof part === 'string' ? part : part.markup;
  }).join('');
  return { html, parts, hasTags, waitSeconds };
}

// Reveal markup, entities and Unicode scalars without splitting them.
export function tokenizeHtml(html) {
  const tokens = [];
  let i = 0;
  while (i < html.length) {
    const head = html[i];
    if (head === '<' && /^<\/?[a-z]|^<[!?]/i.test(html.slice(i, i + 3))) {
      const close = html.indexOf('>', i);
      if (close !== -1) {
        tokens.push(html.slice(i, close + 1));
        i = close + 1;
        continue;
      }
    }
    if (head === '&') {
      const entity = html.slice(i).match(/^&(?:#[0-9]+|#x[0-9a-f]+|[a-z][a-z0-9]*);/i);
      if (entity) {
        tokens.push(entity[0]);
        i += entity[0].length;
        continue;
      }
    }
    const character = String.fromCodePoint(html.codePointAt(i));
    tokens.push(character);
    i += character.length;
  }
  return tokens;
}

export function isMarkup(token) {
  return token.length > 1 && token.startsWith('<');
}

function punctuationPause(character) {
  if (/^[.!?。！？…]$/u.test(character)) return 240;
  if (/^[,;:、，；：]$/u.test(character)) return 120;
  return 0;
}

export function createInlinePlayback(presentation, render, onFinish, { schedule = setTimeout, unschedule = clearTimeout } = {}) {
  const tokens = presentation.parts.flatMap(part => typeof part === 'string'
    ? tokenizeHtml(part).map(token => isMarkup(token) ? { markup: token } : token)
    : [part]);
  const characterDelayMs = 18;
  const maximumTimeoutMs = 2_147_483_647;
  let running = false;
  let timer;
  let index = 0;
  let html = '';
  function continueAfter(delayMs) {
    // Browsers clamp timeouts outside the signed 32-bit range.
    timer = schedule(() => {
      if (!running) return;
      if (delayMs > maximumTimeoutMs) continueAfter(delayMs - maximumTimeoutMs);
      else reveal();
    }, Math.min(delayMs, maximumTimeoutMs));
  }
  function cancel() {
    unschedule(timer);
    running = false;
  }
  function finish() {
    if (!running) return;
    cancel();
    render(presentation.html);
    onFinish();
  }
  function reveal() {
    while (index < tokens.length) {
      const token = tokens[index++];
      if (typeof token === 'number') {
        if (token > 0) { continueAfter(token * 1000); return; }
      } else if (typeof token === 'string') {
        html += token;
        // Apply closing markup and Ruby text at the same instant as the base.
        while (index < tokens.length && typeof tokens[index] === 'object') {
          html += tokens[index++].markup;
        }
        render(html);
        let punctuationDelay = punctuationPause(token);
        let following = index;
        while (following < tokens.length && typeof tokens[following] !== 'string') {
          if (tokens[following++] === 0) punctuationDelay = 0;
        }
        continueAfter(characterDelayMs + (following < tokens.length ? punctuationDelay : 0));
        return;
      } else {
        html += token.markup;
      }
    }
    finish();
  }
  return {
    get running() { return running; },
    start() {
      running = true;
      render('');
      reveal();
    },
    finish,
    cancel
  };
}
