const styles = new Set(['b', 'i', 's', 'ruby']);
const entities = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#039;' };
const graphemes = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
const ALLOWED_TAGS = new Set([
  'B', 'STRONG', 'I', 'EM', 'U', 'S', 'DEL', 'BR', 'RUBY', 'RT', 'RP', 'SPAN', 'SUB', 'SUP'
]);
const DISCARDED_TAGS = new Set([
  'SCRIPT', 'STYLE', 'IFRAME', 'OBJECT', 'EMBED', 'SVG', 'MATH', 'LINK', 'META'
]);
const DISCARDED_PAIRED_RE = /<(script|style|iframe|object|embed|svg|math)\b[^>]*>[\s\S]*?<\/\1\s*>/gi;
const DISCARDED_UNCLOSED_RE = /<(?:script|style|iframe|object|embed|svg|math)\b[\s\S]*$/i;
const DISCARDED_VOID_RE = /<(?:link|meta)\b(?:"[^"]*"|'[^']*'|[^>"'])*>/gi;
const COMMENT_OR_DECL_RE = /<!--[\s\S]*?(?:-->|$)|<![^>]*>|<\?[\s\S]*?(?:\?>|$)/g;
const TAG_RE = /<(\/?)([a-zA-Z][a-zA-Z0-9:-]*)((?:"[^"]*"|'[^']*'|[^>"'])*)>/g;

export function escapeHtml(text) {
  if (!text) return '';
  return String(text).replace(/[&<>"']/g, character => entities[character]);
}

function hasKtoryLiteralClass(attrs) {
  const match = /\bclass\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+))/i.exec(attrs);
  if (!match) return false;
  const value = match[1] ?? match[2] ?? match[3] ?? '';
  return value.split(/\s+/).includes('ktory-literal');
}

function sanitizeHtmlFallback(input) {
  let result = input;
  let previous;
  do {
    previous = result;
    result = result
      .replace(COMMENT_OR_DECL_RE, '')
      .replace(DISCARDED_PAIRED_RE, '')
      .replace(DISCARDED_VOID_RE, '');
  } while (result !== previous);
  result = result.replace(DISCARDED_UNCLOSED_RE, '');
  return result.replace(TAG_RE, (_, slash, rawName, attrs) => {
    const upper = rawName.toUpperCase();
    if (!ALLOWED_TAGS.has(upper)) return '';
    const lower = rawName.toLowerCase();
    if (slash) return lower === 'br' ? '' : `</${lower}>`;
    if (upper === 'SPAN' && hasKtoryLiteralClass(attrs)) return '<span class="ktory-literal">';
    return `<${lower}>`;
  });
}

// Rich text is presentation data, never an executable document or resource request.
export function sanitizeHtml(html) {
  if (!html) return '';
  const input = String(html);
  if (typeof DOMParser === 'function' && typeof document !== 'undefined' && typeof Node !== 'undefined') {
    const source = new DOMParser().parseFromString(input, 'text/html');
    function copy(node, parent) {
      if (node.nodeType === Node.TEXT_NODE) {
        parent.appendChild(document.createTextNode(node.textContent));
        return;
      }
      if (node.nodeType !== Node.ELEMENT_NODE) return;
      const tag = node.tagName.toUpperCase();
      if (DISCARDED_TAGS.has(tag)) return;
      const output = ALLOWED_TAGS.has(tag) ? document.createElement(tag.toLowerCase()) : parent;
      if (tag === 'SPAN' && node.classList.contains('ktory-literal')) output.className = 'ktory-literal';
      if (output !== parent) parent.appendChild(output);
      for (const child of node.childNodes) copy(child, output);
    }
    const result = document.createElement('div');
    for (const child of source.body.childNodes) copy(child, result);
    return result.innerHTML;
  }
  return sanitizeHtmlFallback(input);
}

function argument(tag, name) {
  return tag.positionalArgs?.[0] ?? Object.entries(tag.namedArgs ?? {})
    .find(([key]) => key.toLowerCase() === name)?.[1];
}

// Keep native markup intact where the host already supports it. Literal text,
// annotation data and text shown in names or choices are always escaped.
export function inlinePresentation(value, fallback = '', rich = false) {
  const renderText = text => rich ? text : escapeHtml(text);
  if (!Array.isArray(value?.segments)) {
    const html = renderText(value?.content ?? fallback);
    return { html, parts: [html], waitSeconds: 0 };
  }
  const parts = [];
  const ruby = [];
  let waitSeconds = 0;
  for (const segment of value.segments) {
    if (segment.kind === 'tag') {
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
  return { html, parts, waitSeconds };
}

// Keep HTML tags and entities intact, and reveal text in grapheme clusters.
export function tokenizeHtml(html) {
  const tokens = [];
  let offset = 0;
  for (const match of html.matchAll(/<(?:\/?[a-z]|[!?])[^>]*>|&(?:#[0-9]+|#x[0-9a-f]+|[a-z][a-z0-9]*);/gi)) {
    for (const { segment } of graphemes.segment(html.slice(offset, match.index))) tokens.push(segment);
    tokens.push(match[0]);
    offset = match.index + match[0].length;
  }
  for (const { segment } of graphemes.segment(html.slice(offset))) tokens.push(segment);
  return tokens;
}

function punctuationPause(character) {
  if (/^[.!?。！？…]\p{M}*$/u.test(character)) return 240;
  if (/^[,;:、，；：]\p{M}*$/u.test(character)) return 120;
  return 0;
}

export function createInlinePlayback(presentation, render, onFinish, { schedule = setTimeout, unschedule = clearTimeout } = {}) {
  const tokens = presentation.parts.flatMap(part => typeof part === 'string'
    ? tokenizeHtml(part).map(token => /^<(?:\/?[a-z]|[!?]).*>$/is.test(token) ? { markup: token } : token)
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
