let vscode;
try {
  vscode = require('vscode');
} catch {
  // Allow linter core logic to be tested in standard Node.js without vscode environment
}
const fs = require('node:fs/promises');
const path = require('node:path');
const { pathToFileURL } = require('node:url');

const declarationGlob = '**/ktory.tags.json';
const generatedDirectories = [
  'node_modules', '.git', 'Library', 'Temp', 'Logs', 'obj', 'bin', 'artifacts',
  'Intermediate', 'Saved', '.godot', 'UserSettings', '.vs', '.idea', 'Build', 'Builds',
  'MemoryCaptures', 'Recordings'
];
const generatedDirectoryNames = new Set(generatedDirectories.map(name => name.toLowerCase()));
const generatedGlob = `**/{${generatedDirectories.join(',')}}/**`;

let runtimePromise = null;

function getLintRuntime(readerDir) {
  if (!runtimePromise) {
    runtimePromise = (async () => {
      const bytes = await fs.readFile(path.join(readerDir, 'ktory_wasm.wasm'));
      const { createKtoryWasm } = await import(pathToFileURL(path.join(readerDir, 'ktory-wasm.js')).href);
      return createKtoryWasm(bytes);
    })().catch(err => {
      runtimePromise = null;
      throw err;
    });
  }
  return runtimePromise;
}

async function lintScript(script, readerDir) {
  const runtime = await getLintRuntime(readerDir);
  return runtime.lint(script);
}

async function lintProject(script, files, readerDir) {
  const runtime = await getLintRuntime(readerDir);
  return runtime.lintWithProjectDeclarations(script, files);
}

async function createLintSession(readerDir) {
  const runtime = await getLintRuntime(readerDir);
  return runtime.createLintSession?.() ?? null;
}

async function inspectDeclarations(files, readerDir) {
  const runtime = await getLintRuntime(readerDir);
  return runtime.inspectDeclarations?.(files ?? null) ?? { builtins: [], tags: [] };
}

function asciiEq(a, b) {
  return typeof a === 'string' && typeof b === 'string' && a.toLowerCase() === b.toLowerCase();
}

function allTagMetadata(tagMetadata) {
  return [
    ...(tagMetadata?.builtins || []),
    ...(tagMetadata?.tags || []),
  ];
}

function findTagMetadata(tagMetadata, name) {
  if (!name) return null;
  return allTagMetadata(tagMetadata).find(tag => asciiEq(tag.name, name)) || null;
}

function stageCatalog(readerDir) {
  const tags = require(path.join(readerDir, 'web-stage', 'standard_tags.json'));
  const animations = require(path.join(readerDir, 'web-stage', 'animations.json'));
  return {
    tags: tags.map(tag => ({ ...tag, standard: true, summary: tag.description?.en })),
    animations,
  };
}

// Project declarations take precedence. A custom tag with an argument called
// "animation" does not automatically acquire the Stage Standard vocabulary.
function animationPhase(tag) {
  if (!tag?.params?.some(p => asciiEq(p.name, 'animation') && p.type === 'any')) return null;
  switch (tag.name.toLowerCase()) {
    case 'portraitenter': case 'showui': return 'enter';
    case 'portraitexit': case 'hideui': return 'exit';
    default: return null;
  }
}

function animationMetadata(animations, name, phase) {
  if (!phase || !name) return null;
  const key = name.toLowerCase();
  if (!animations || !Object.hasOwn(animations, key)) return null;
  const params = animations[key].params.filter(p => !p.phase || p.phase === phase).map(p => {
    let summary = p.enum?.join(' | ');
    if (p.min != null) summary = p.max == null ? '≥ ' + p.min : p.min + ' … ' + p.max;
    if (p.exclusiveMin != null) summary = '> ' + p.exclusiveMin;
    return { ...p, summary };
  });
  return { name: key, params, preset: true };
}

// Validate the Core's parsed values with the same preset implementation as
// the Reader. Never search raw source for calls inside prose or comments.
async function animationDiagnostics(story, metadata, readerDir) {
  if (story?.tagCheckDisabled) return [];
  // The Core includes named scalar arguments as well as structured values.
  // Load the preset validator only for an actual Stage animation argument.
  let animationPreset;
  const diagnostics = [];
  for (const tag of story?.parameterizedTags ?? []) {
    if (!Object.keys(tag.namedArgs).some(key => asciiEq(key, 'animation'))) continue;
    const phase = animationPhase(findTagMetadata(metadata, tag.name));
    if (!phase) continue;
    const args = new Map(Object.entries(tag.namedArgs).map(([key, value]) => [key.toLowerCase(), value]));
    animationPreset ??= (await import(pathToFileURL(path.join(readerDir, 'web-stage', 'stage-reducer.js')).href)).animationPreset;
    const ui = /^(show|hide)ui$/i.test(tag.name);
    const value = args.get('animation');
    let error;
    if (ui && (tag.positionalArgs.length || args.has('seconds'))) {
      error = 'Choose either animation or seconds.';
    } else if (!animationPreset(value, phase === 'enter', ui)) {
      const preset = animationMetadata(metadata.animations, value?.name, phase);
      error = preset ? 'Invalid animation. Expected ' + formatTagSignature(preset) : 'Invalid animation arguments.';
    }
    if (error) {
      diagnostics.push({
        code: 'stage.invalid-argument', severity: 2, message: '.' + tag.name + ' — ' + error,
        line: tag.line, endLine: tag.endLine, column: tag.column, endColumn: tag.endColumn,
      });
    }
  }
  return diagnostics;
}

function formatTagSignature(tag) {
  const params = tag.params || [];
  const prefix = tag.preset ? '' : '.';
  if (!params.length) {
    return tag.openArgs ? `${prefix}${tag.name}(...)` : `${prefix}${tag.name}`;
  }
  const rendered = params.map(param => {
    const opt = param.required ? '' : '?';
    return `${param.name}${opt}: ${param.type || 'any'}`;
  });
  if (tag.openArgs) rendered.push('...');
  return `${prefix}${tag.name}(${rendered.join(', ')})`;
}

function formatTagMarkdown(tag) {
  const lines = [
    '```ktory',
    formatTagSignature(tag),
    '```',
    tag.preset ? '_Animation preset_' : tag.standard ? '_Stage Standard_' :
      tag.builtin ? '_Built-in stage tag_' : '_Project stage tag (`ktory.tags.json`)_',
  ];
  if (tag.summary) lines.push('', tag.summary);
  if (tag.params && tag.params.length) {
    lines.push('', '**Parameters:**');
    for (const param of tag.params) {
      const flags = [
        param.type || 'any',
        param.required ? 'required' : 'optional',
        param.positional ? 'positional' : 'named',
      ].join(', ');
      const desc = param.summary ? ` — ${param.summary}` : '';
      lines.push(`- \`${param.name}\` (${flags})${desc}`);
    }
  }
  if (tag.openArgs) {
    lines.push('', '_Accepts additional open arguments._');
  }
  return lines.join('\n');
}

function formatParameterMarkdown(tag, param) {
  const flags = [
    param.required ? 'required' : 'optional',
    param.positional ? 'positional' : 'named',
  ].join(', ');
  const lines = [
    '```ktory',
    `${param.name}: ${param.type || 'any'} (${flags})`,
    '```',
  ];
  if (param.summary) lines.push('', param.summary);
  lines.push('', `Parameter of \`${formatTagSignature(tag)}\`.`);
  return lines.join('\n');
}

function formatSpeakerMarkdown(speaker) {
  const heading = speaker.id
    ? `**Speaker** \`${speaker.id}\``
    : '**Speaker**';
  const lines = [heading];
  const entries = Object.entries(speaker.names || {});
  if (entries.length) {
    lines.push('');
    for (const [locale, displayName] of entries) {
      lines.push(`- \`${locale}\`: ${displayName}`);
    }
  }
  if (speaker.filePath && speaker.line > 0) {
    lines.push('', `_Declared in \`${speaker.filePath}\` (line ${speaker.line})_`);
  }
  return lines.join('\n');
}

function scanLineContext(lineText, upToIndex) {
  let quote = null;
  let escaped = false;
  let inRaw = false;
  let rawLen = 0;
  let commentStart = -1;
  const limit = Math.min(upToIndex, lineText.length);
  for (let i = 0; i < limit; i++) {
    const ch = lineText[i];
    if (inRaw) {
      if (ch === "'") {
        let run = 1;
        while (i + run < lineText.length && lineText[i + run] === "'") run++;
        if (run >= rawLen) {
          inRaw = false;
          i += run - 1;
          continue;
        }
        i += run - 1;
      }
      continue;
    }
    if (quote) {
      if (escaped) {
        escaped = false;
      } else if (ch === '\\') {
        escaped = true;
      } else if (ch === quote) {
        quote = null;
      }
      continue;
    }
    if (ch === "'" && lineText.slice(i, i + 3) === "'''") {
      let run = 3;
      while (i + run < lineText.length && lineText[i + run] === "'") run++;
      inRaw = true;
      rawLen = run;
      i += run - 1;
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
      continue;
    }
    if (ch === '/' && lineText[i + 1] === '/') {
      commentStart = i;
      break;
    }
  }
  return {
    inString: quote !== null || inRaw,
    quote,
    inComment: commentStart !== -1 && commentStart <= upToIndex,
    commentStart,
  };
}

function codePrefixWithoutComment(lineText) {
  const ctx = scanLineContext(lineText, lineText.length);
  return ctx.commentStart === -1 ? lineText : lineText.slice(0, ctx.commentStart);
}

// A comma belongs to the innermost list. Keep offsets so hover and
// completion agree even while the outer tag is still being written.
function argumentSegments(code, open) {
  const segments = [];
  let quote = null;
  let depth = 0;
  let start = open + 1;
  let position = 0;
  for (let i = start; i <= code.length; ++i) {
    const ch = code[i];
    if (quote && ch) {
      if (ch === '\\' && i + 1 < code.length) ++i;
      else if (ch === quote) quote = null;
      continue;
    }
    if (ch === '"' || ch === "'") quote = ch;
    else if (ch === '(') depth++;
    else if (ch === ')' && depth) depth--;
    else if (!ch || (!depth && (ch === ')' || ch === ','))) {
      const text = code.slice(start, i);
      const named = /^(\s*)([\p{L}_][\p{L}\p{Nd}_-]*)\s*[=:]\s*/u.exec(text);
      const name = named?.[2];
      const value = named ? text.slice(named[0].length) : text.trimStart();
      const valueStart = i - value.length;
      const valueName = /^([\p{L}_][\p{L}\p{Nd}_]*)\(/u.exec(value)?.[1];
      segments.push({ text, start, end: i, name, position, value, valueStart, valueName });
      if (!name && value) position++;
      if (ch !== ',') break;
      start = i + 1;
    }
  }
  return segments;
}

function detectTagCallContext(prefix) {
  // Find the nearest unclosed '(' belonging to a '.tagName(' outside strings.
  const ctx = scanLineContext(prefix, prefix.length);
  if (ctx.inComment) return null;

  const parens = [];
  let quote = null;
  let escaped = false;
  let inRaw = false;
  let rawLen = 0;
  for (let i = 0; i < prefix.length; i++) {
    const ch = prefix[i];
    if (inRaw) {
      if (ch === "'") {
        let run = 1;
        while (i + run < prefix.length && prefix[i + run] === "'") run++;
        if (run >= rawLen) {
          inRaw = false;
          i += run - 1;
          continue;
        }
        i += run - 1;
      }
      continue;
    }
    if (quote) {
      if (escaped) escaped = false;
      else if (ch === '\\') escaped = true;
      else if (ch === quote) quote = null;
      continue;
    }
    if (ch === "'" && prefix.slice(i, i + 3) === "'''") {
      let run = 3;
      while (i + run < prefix.length && prefix[i + run] === "'") run++;
      inRaw = true;
      rawLen = run;
      i += run - 1;
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
      continue;
    }
    if (ch === '(') parens.push(i);
    else if (ch === ')' && parens.length) parens.pop();
  }
  if (!parens.length) return null;
  const openIdx = parens.pop();
  const tagAt = index => /(?:^|[\s#)<])\.([\p{L}_][\p{L}\p{Nd}_-]*)$/u.exec(prefix.slice(0, index))?.[1];
  let tagName = tagAt(openIdx);
  let outer;
  if (!tagName && parens.length) {
    const parent = parens.pop();
    tagName = tagAt(parent);
    if (!tagName) return null;
    outer = argumentSegments(prefix, parent).at(-1);
    if (!outer.valueName || outer.valueStart + outer.valueName.length !== openIdx) return null;
  }
  if (!tagName) return null;
  const segments = argumentSegments(prefix, openIdx);
  const current = segments.pop();
  return {
    tagName,
    inString: ctx.inString,
    outer,
    positionalCount: current.position,
    usedNamedArgs: new Set(segments.filter(s => s.name).map(s => s.name.toLowerCase())),
    currentNamedParam: current.name ?? null,
    currentNamedValue: current.name ? current.value : null,
    typingName: !current.name && !ctx.inString
      ? /^\s*([\p{L}\p{Nd}_-]*)$/u.exec(current.text)?.[1] ?? null
      : null,
    currentSegment: current.text,
  };
}

function detectStageTagPrefix(prefix) {
  const ctx = scanLineContext(prefix, prefix.length);
  if (ctx.inComment || ctx.inString) return null;

  // Triggered right after '#' at line start: suggest '#.' + stage tags.
  if (/^\s*#$/.test(prefix)) {
    return { typed: '', insertDot: true };
  }

  // Match '.tagPrefix' only in valid stage tag positions:
  // 1. Continuation line: '  .tag'
  // 2. Directive anchor or header: '#.tag', '#choice.tag', '#else.tag'
  // 3. Chained after ')' or previous '.tag': ').tag' or ' .wait.tag'
  // 4. Trailing after whitespace (excluding '...' ellipsis): ' .tag'
  const dotMatch = /\.([a-zA-Z0-9_-]*)$/.exec(prefix);
  if (!dotMatch) return null;
  const dotIndex = dotMatch.index;
  const beforeDot = prefix.slice(0, dotIndex);
  if (beforeDot.endsWith('.')) return null; // Ignore '..' / '...' ellipses

  const validBeforeDot =
    /^\s*$/.test(beforeDot) ||
    /^\s*#(?:choice|else)?$/.test(beforeDot) ||
    /\)\s*$/.test(beforeDot) ||
    /\s$/.test(beforeDot) ||
    /(?:^|[\s#)<])\.[a-zA-Z_][a-zA-Z0-9_-]*$/.test(beforeDot);

  if (!validBeforeDot) return null;
  // Do not trigger on bare prose lines that don't start with a valid statement marker unless indented continuation
  return { typed: dotMatch[1], insertDot: false };
}

function detectTagHoverAt(lineText, character) {
  const ctx = scanLineContext(lineText, character);
  if (ctx.inComment) return null;
  const code = codePrefixWithoutComment(lineText);
  // Scan all '.tagName(...)' occurrences outside strings/raw fences.
  let quote = null;
  let escaped = false;
  let inRaw = false;
  let rawLen = 0;
  for (let i = 0; i < code.length; i++) {
    const ch = code[i];
    if (inRaw) {
      if (ch === "'") {
        let run = 1;
        while (i + run < code.length && code[i + run] === "'") run++;
        if (run >= rawLen) {
          inRaw = false;
          i += run - 1;
          continue;
        }
        i += run - 1;
      }
      continue;
    }
    if (quote) {
      if (escaped) escaped = false;
      else if (ch === '\\') escaped = true;
      else if (ch === quote) quote = null;
      continue;
    }
    if (ch === "'" && code.slice(i, i + 3) === "'''") {
      let run = 3;
      while (i + run < code.length && code[i + run] === "'") run++;
      inRaw = true;
      rawLen = run;
      i += run - 1;
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
      continue;
    }
    if (ch === '.' && (i === 0 || code[i - 1] !== '.')) {
      const prevCh = i > 0 ? code[i - 1] : '';
      const validStart = i === 0 || /[\s#)<]/.test(prevCh) ||
        (i > 1 && /[a-zA-Z0-9_-]/.test(prevCh) && /(?:^|[\s#)<])(?:\.[a-zA-Z_][a-zA-Z0-9_-]*)+$/.test(code.slice(0, i)));
      if (!validStart) continue;
      const nameMatch = /^([a-zA-Z_][a-zA-Z0-9_-]*)/.exec(code.slice(i + 1));
      if (!nameMatch) continue;
      const tagName = nameMatch[1];
      const nameStart = i;
      const nameEnd = i + 1 + tagName.length;
      if (character >= nameStart && character <= nameEnd) {
        return { kind: 'tag', tagName, start: nameStart, end: nameEnd };
      }
      // If followed by '(', inspect parameters inside the parentheses.
      if (code[nameEnd] === '(') {
        const args = argumentSegments(code, nameEnd);
        const arg = args.find(a => a.start <= character && character < a.end);
        if (arg) {
          if (arg.valueName && character >= arg.valueStart) {
            const open = arg.valueStart + arg.valueName.length;
            const inner = argumentSegments(code, open).find(a => a.start <= character && character < a.end);
            if (inner?.name) {
              const start = inner.start + inner.text.indexOf(inner.name);
              const end = start + inner.name.length;
              if (character >= start && character <= end) {
                return { kind: 'param', tagName, outer: arg, paramName: inner.name, start, end };
              }
            }
            if (character <= open && asciiEq(arg.name, 'animation')) {
              return { kind: 'tag', tagName, outer: arg, start: arg.valueStart, end: open };
            }
          }
          if (arg.name) {
            const start = arg.start + arg.text.indexOf(arg.name);
            const end = start + arg.name.length;
            if (character >= start && character <= end) {
              return { kind: 'param', tagName, paramName: arg.name, start, end };
            }
          } else {
            const end = arg.valueStart + arg.value.trimEnd().length;
            if (character >= arg.valueStart && character <= end && end > arg.valueStart) {
              return { kind: 'positional', tagName, positionalIndex: arg.position, start: arg.valueStart, end };
            }
          }
        }
        i = args.at(-1).end;
      }
    }
  }
  return null;
}

function resolveFileUri(doc, filePath, story, projectFolderUri, vs) {
  if (projectFolderUri && filePath) {
    return vs.Uri.joinPath(projectFolderUri, filePath);
  }
  if (!filePath || filePath === story?.current) {
    return doc.uri;
  }
  return null;
}

function rangeFromSpan(line, column, endColumn, vs) {
  const zeroLine = Math.max(0, line - 1);
  const startCol = Math.max(0, column - 1);
  const endCol = Math.max(startCol, endColumn - 1);
  return new vs.Range(new vs.Position(zeroLine, startCol), new vs.Position(zeroLine, endCol));
}

function jumpTargetCandidates(story, typed) {
  const [file, section] = typed.split('#');
  const directory = path.posix.dirname(story.current);
  const candidates = [];
  for (const entry of story.files || []) {
    const relative = path.posix.relative(directory, entry.filePath);
    const label = file.startsWith('/') ? '/' + entry.filePath : file.startsWith('./') ? './' + relative : relative;
    if (section === undefined && entry.filePath === story.current) {
      candidates.push(...entry.sections.filter(s => s.name !== 'root').map(s => ({
        label: s.name,
        detail: `Section in ${entry.filePath} (line ${s.startLine})`,
      })));
    } else if (section === undefined) {
      candidates.push({ label, detail: `Script file (${entry.filePath})` });
    } else if ([label, label.replace(/\.ktr$/i, '')].includes(file)) {
      candidates.push(...entry.sections.filter(s => s.name !== 'root').map(s => ({
        label: file + '#' + s.name,
        detail: `Section in ${entry.filePath} (line ${s.startLine})`,
      })));
    }
  }
  return candidates;
}

function metadataForContext(metadata, context) {
  const tag = findTagMetadata(metadata, context.tagName);
  if (!context.outer) return tag;
  if (!asciiEq(context.outer.name, 'animation')) return null;
  return animationMetadata(metadata?.animations, context.outer.valueName, animationPhase(tag));
}

function provideCompletionItemsForDocument(doc, position, { story, tagMetadata }, vs = vscode) {
  const lineText = doc.lineAt(position.line).text;
  const prefix = lineText.slice(0, position.character);

  // 1. Jump / call targets: -> Target or => Target (single-file and multi-file)
  const jumpMatch = /^\s*(?:->|=>)\s+([^\s]*)$/.exec(prefix);
  if (jumpMatch && story) {
    const candidates = jumpTargetCandidates(story, jumpMatch[1]);
    return candidates.map(({ label, detail }) => {
      const item = new vs.CompletionItem(label, vs.CompletionItemKind.Reference);
      item.detail = detail;
      item.range = new vs.Range(position.translate(0, -jumpMatch[1].length), position);
      return item;
    });
  }

  // 2. Inside tag parentheses: .tagName(arg1, param=...)
  const callCtx = detectTagCallContext(prefix);
  if (callCtx) {
    // Special case: .track(source="...") or .track("...") target completion
    if (asciiEq(callCtx.tagName, 'track') && callCtx.inString && story) {
      const quoteMatch = /["']([^"']*)$/.exec(callCtx.currentSegment);
      if (quoteMatch && (callCtx.currentNamedParam === null || asciiEq(callCtx.currentNamedParam, 'source'))) {
        const candidates = jumpTargetCandidates(story, quoteMatch[1]);
        return candidates.map(({ label, detail }) => {
          const item = new vs.CompletionItem(label, vs.CompletionItemKind.Reference);
          item.detail = detail;
          item.range = new vs.Range(position.translate(0, -quoteMatch[1].length), position);
          return item;
        });
      }
    }
    const tag = metadataForContext(tagMetadata, callCtx);
    const phase = animationPhase(tag);
    const speakers = [];
    if (phase && /^portrait/i.test(tag.name) && !callCtx.inString &&
        !callCtx.positionalCount && !callCtx.usedNamedArgs.has('speaker')) {
      const typed = asciiEq(callCtx.currentNamedParam, 'speaker') ? callCtx.currentNamedValue : callCtx.typingName;
      if (typed !== null && /^[\p{L}\p{Nd}_-]*$/u.test(typed)) {
        for (const speaker of story?.speakers || []) {
          if (!speaker.id) continue;
          const item = new vs.CompletionItem(speaker.id, vs.CompletionItemKind.Reference);
          item.documentation = new vs.MarkdownString(formatSpeakerMarkdown(speaker));
          item.range = new vs.Range(position.translate(0, -typed.length), position);
          speakers.push(item);
        }
        if (callCtx.currentNamedParam) return speakers;
      }
    }
    if (tag && !callCtx.inString && callCtx.currentNamedParam && /^[\w-]*$/.test(callCtx.currentNamedValue)) {
      const parameter = tag.params?.find(p => asciiEq(p.name, callCtx.currentNamedParam));
      const presets = phase && asciiEq(parameter?.name, 'animation') && tagMetadata.animations;
      const values = presets ? Object.keys(presets) : parameter?.enum;
      if (values) {
        return values.map(value => {
          const item = new vs.CompletionItem(value, presets ? vs.CompletionItemKind.Function : vs.CompletionItemKind.Value);
          if (presets) item.detail = formatTagSignature(animationMetadata(presets, value, phase));
          item.range = new vs.Range(position.translate(0, -callCtx.currentNamedValue.length), position);
          return item;
        });
      }
    }
    if (tag && callCtx.typingName !== null) {
      const params = tag.params || [];
      const items = speakers;
      let posIdx = 0;
      for (const param of params) {
        if (phase && /^(show|hide)ui$/i.test(tag.name)) {
          if (param.name === 'seconds' && callCtx.usedNamedArgs.has('animation')) continue;
          if (param.name === 'animation' && (callCtx.positionalCount || callCtx.usedNamedArgs.has('seconds'))) continue;
        }
        const isPositional = Boolean(param.positional);
        const alreadyCoveredByPositional = isPositional && posIdx < callCtx.positionalCount;
        if (isPositional) posIdx++;
        if (alreadyCoveredByPositional || callCtx.usedNamedArgs.has(param.name.toLowerCase())) {
          continue;
        }
        const item = new vs.CompletionItem(param.name, vs.CompletionItemKind.Property);
        const reqLabel = param.required ? 'required' : 'optional';
        const posLabel = isPositional ? 'positional' : 'named';
        item.detail = `${param.type || 'any'} (${reqLabel}, ${posLabel})`;
        if (param.summary) {
          item.documentation = new vs.MarkdownString(formatParameterMarkdown(tag, param));
        }
        item.insertText = `${param.name}=`;
        item.sortText = `${param.required ? '0' : '1'}_${param.name}`;
        item.range = new vs.Range(position.translate(0, -callCtx.typingName.length), position);
        items.push(item);
      }
      return items;
    }
    return [];
  }

  // 3. Stage tags after '.' or '#'
  const tagPrefix = detectStageTagPrefix(prefix);
  if (tagPrefix) {
    const tags = allTagMetadata(tagMetadata);
    return tags.map(tag => {
      const item = new vs.CompletionItem(tag.name, vs.CompletionItemKind.Function);
      item.detail = formatTagSignature(tag);
      item.documentation = new vs.MarkdownString(formatTagMarkdown(tag));
      item.insertText = tagPrefix.insertDot ? `.${tag.name}` : tag.name;
      item.sortText = `${tag.builtin ? '1' : '0'}_${tag.name}`;
      if (!tagPrefix.insertDot) {
        item.range = new vs.Range(position.translate(0, -tagPrefix.typed.length), position);
      }
      return item;
    });
  }

  // 4. Speaker aliases at line start (or when typing a speaker prefix before ':')
  if (story?.speakers?.length) {
    const speakerMatch = /^(\s*)([a-zA-Z0-9_-]*)$/.exec(prefix);
    if (speakerMatch && !/^\s*[@#:=*+\-/>.]/.test(prefix)) {
      const typed = speakerMatch[2];
      const afterCursor = lineText.slice(position.character);
      const hasColon = /^\s*[:：]/.test(afterCursor);
      const seen = new Set();
      const items = [];
      for (const speaker of story.speakers) {
        const primaryAlias = speaker.id || speaker.aliases?.[0];
        if (!primaryAlias || seen.has(primaryAlias)) continue;
        seen.add(primaryAlias);
        const displayPreview = Object.entries(speaker.names || {})
          .map(([lang, name]) => `${lang}: ${name}`)
          .join(' | ');
        const item = new vs.CompletionItem(primaryAlias, vs.CompletionItemKind.Variable);
        item.detail = displayPreview || (speaker.inherited ? 'Shared speaker (_project.ktr)' : 'Speaker');
        item.documentation = new vs.MarkdownString(formatSpeakerMarkdown(speaker));
        item.insertText = hasColon ? primaryAlias : `${primaryAlias}: `;
        item.range = new vs.Range(position.translate(0, -typed.length), position);
        items.push(item);
      }
      return items;
    }
  }

  return [];
}

function provideHoverForDocument(doc, position, { story, tagMetadata }, vs = vscode) {
  const lineText = doc.lineAt(position.line).text;
  const oneBasedLine = position.line + 1;
  const oneBasedCol = position.character + 1;

  // 1. Stage tag or tag parameter hover
  const tagHit = detectTagHoverAt(lineText, position.character);
  if (tagHit) {
    const tag = metadataForContext(tagMetadata, tagHit);
    if (tag) {
      const range = new vs.Range(position.line, tagHit.start, position.line, tagHit.end);
      if (tagHit.kind === 'tag') {
        return new vs.Hover(new vs.MarkdownString(formatTagMarkdown(tag)), range);
      }
      if (tagHit.kind === 'param') {
        const param = (tag.params || []).find(p => asciiEq(p.name, tagHit.paramName));
        if (param) {
          return new vs.Hover(new vs.MarkdownString(formatParameterMarkdown(tag, param)), range);
        }
      }
      if (tagHit.kind === 'positional') {
        const positionalParams = (tag.params || []).filter(p => p.positional);
        const param = positionalParams[tagHit.positionalIndex];
        if (param) {
          return new vs.Hover(new vs.MarkdownString(formatParameterMarkdown(tag, param)), range);
        }
      }
    }
  }

  // 2. Speaker alias hover (declaration or dialogue line)
  if (story?.speakerReferences?.length && story?.speakers?.length) {
    const spkRef = story.speakerReferences.find(ref =>
      ref.filePath === story.current &&
      ref.line === oneBasedLine &&
      oneBasedCol >= ref.column &&
      oneBasedCol <= ref.endColumn
    );
    if (spkRef) {
      const speaker = story.speakers.find(s =>
        (spkRef.declarationFilePath && s.filePath === spkRef.declarationFilePath && s.line === spkRef.declarationLine) ||
        (s.id && s.id === spkRef.alias) ||
        (s.aliases || []).includes(spkRef.alias)
      );
      if (speaker) {
        return new vs.Hover(
          new vs.MarkdownString(formatSpeakerMarkdown(speaker)),
          rangeFromSpan(spkRef.line, spkRef.column, spkRef.endColumn, vs)
        );
      }
    }
  }

  // 3. Resolved jump / call / track target hover
  if (story?.definitions?.length) {
    const def = story.definitions.find(item => item.line === oneBasedLine);
    if (def) {
      const secRef = (story.sectionReferences || []).find(ref =>
        ref.filePath === story.current &&
        ref.line === oneBasedLine &&
        ref.kind !== 'declaration'
      );
      const targetFile = (story.files || []).find(f => f.filePath === def.filePath);
      const targetSection = secRef
        ? targetFile?.sections?.find(s => asciiEq(s.name, secRef.targetSection))
        : null;
      const lines = [
        targetSection
          ? `**Section** \`${targetSection.name}\``
          : `**Target** \`${def.target}\``,
        '',
        targetSection
          ? `Defined in \`${def.filePath}\` (lines ${targetSection.startLine}–${targetSection.endLine})`
          : `Defined in \`${def.filePath}\` (line ${def.targetLine})`,
      ];
      const range = secRef ? rangeFromSpan(secRef.line, secRef.column, secRef.endColumn, vs) : undefined;
      return new vs.Hover(new vs.MarkdownString(lines.join('\n')), range);
    }
  }

  return null;
}

function provideDocumentSymbolsForDocument(doc, story, vs = vscode) {
  if (!story) return [];
  const symbols = [];
  const maxLine = Math.max(0, doc.lineCount - 1);

  const localSpeakers = (story.speakers || []).filter(s => !s.inherited && s.filePath === story.current);
  for (const speaker of localSpeakers) {
    const lineIdx = Math.max(0, Math.min(maxLine, speaker.line - 1));
    const lineRange = doc.lineAt(lineIdx).range;
    const label = speaker.id ? `@speaker ${speaker.id}` : '@speaker';
    const detail = Object.entries(speaker.names || {})
      .map(([lang, name]) => `${lang}: ${name}`)
      .join(' | ');
    symbols.push(new vs.DocumentSymbol(
      label,
      detail,
      vs.SymbolKind.Constant,
      lineRange,
      lineRange
    ));
  }

  const currentFile = (story.files || []).find(f => f.filePath === story.current);
  for (const section of currentFile?.sections || []) {
    if (section.name === 'root') continue;
    const startIdx = Math.max(0, Math.min(maxLine, section.startLine - 1));
    const endIdx = Math.max(startIdx, Math.min(maxLine, section.endLine - 1));
    const fullRange = new vs.Range(doc.lineAt(startIdx).range.start, doc.lineAt(endIdx).range.end);
    const selectionRange = doc.lineAt(startIdx).range;
    symbols.push(new vs.DocumentSymbol(
      section.name,
      `lines ${section.startLine}–${section.endLine}`,
      vs.SymbolKind.Namespace,
      fullRange,
      selectionRange
    ));
  }

  return symbols;
}

function provideDefinitionForDocument(doc, position, story, projectFolderUri, vs = vscode) {
  if (!story) return [];
  const oneBasedLine = position.line + 1;
  const oneBasedCol = position.character + 1;

  // 1. Speaker alias -> @speaker declaration
  const spkRef = (story.speakerReferences || []).find(ref =>
    ref.filePath === story.current &&
    ref.line === oneBasedLine &&
    oneBasedCol >= ref.column &&
    oneBasedCol <= ref.endColumn &&
    ref.declarationFilePath &&
    ref.declarationLine > 0
  );
  if (spkRef) {
    const uri = resolveFileUri(doc, spkRef.declarationFilePath, story, projectFolderUri, vs);
    if (uri) {
      return [new vs.Location(uri, new vs.Position(Math.max(0, spkRef.declarationLine - 1), 0))];
    }
  }

  // 2. Jump / call / track -> section definition (single-file and multi-file)
  const hits = (story.definitions || []).filter(item => item.line === oneBasedLine);
  return hits.flatMap(item => {
    const uri = resolveFileUri(doc, item.filePath, story, projectFolderUri, vs);
    if (!uri) return [];
    return [new vs.Location(uri, new vs.Position(Math.max(0, item.targetLine - 1), 0))];
  });
}

function findSymbolAtPosition(story, position) {
  if (!story) return null;
  const oneBasedLine = position.line + 1;
  const oneBasedCol = position.character + 1;

  const secRef = (story.sectionReferences || []).find(ref =>
    ref.filePath === story.current &&
    ref.line === oneBasedLine &&
    oneBasedCol >= ref.column &&
    oneBasedCol <= ref.endColumn
  );
  if (secRef) {
    return { kind: 'section', ref: secRef };
  }

  const spkRef = (story.speakerReferences || []).find(ref =>
    ref.filePath === story.current &&
    ref.line === oneBasedLine &&
    oneBasedCol >= ref.column &&
    oneBasedCol <= ref.endColumn
  );
  if (spkRef) {
    return { kind: 'speaker', ref: spkRef };
  }
  return null;
}

function matchingSectionReferences(story, secRef) {
  return (story.sectionReferences || []).filter(item =>
    item.targetFilePath === secRef.targetFilePath &&
    asciiEq(item.targetSection, secRef.targetSection)
  );
}

function matchingSpeakerReferences(story, spkRef) {
  return (story.speakerReferences || []).filter(item => {
    if (spkRef.declarationFilePath && spkRef.declarationLine > 0) {
      return item.declarationFilePath === spkRef.declarationFilePath &&
        item.declarationLine === spkRef.declarationLine &&
        item.alias === spkRef.alias;
    }
    return item.filePath === spkRef.filePath && item.alias === spkRef.alias;
  });
}

function provideReferencesForDocument(doc, position, story, projectFolderUri, includeDeclaration = true, vs = vscode) {
  const symbol = findSymbolAtPosition(story, position);
  if (!symbol) return [];
  const matches = symbol.kind === 'section'
    ? matchingSectionReferences(story, symbol.ref).filter(item => includeDeclaration || item.kind !== 'declaration')
    : matchingSpeakerReferences(story, symbol.ref).filter(item => includeDeclaration || !item.isDeclaration);

  return matches.flatMap(item => {
    const uri = resolveFileUri(doc, item.filePath, story, projectFolderUri, vs);
    if (!uri) return [];
    return [new vs.Location(uri, rangeFromSpan(item.line, item.column, item.endColumn, vs))];
  });
}

const reservedSectionNames = new Set(['root', 'end', 'return', 'break']);

function isValidSectionRename(name) {
  if (!name || reservedSectionNames.has(name.toLowerCase())) return false;
  return /^[\p{L}\p{N}_-]+$/u.test(name);
}

function isValidSpeakerIdRename(name) {
  return /^[a-zA-Z0-9_-]+$/.test(name);
}

function prepareRenameForDocument(doc, position, story, vs = vscode) {
  const symbol = findSymbolAtPosition(story, position);
  if (!symbol) return null;
  const ref = symbol.ref;
  return {
    range: rangeFromSpan(ref.line, ref.column, ref.endColumn, vs),
    placeholder: symbol.kind === 'section' ? ref.name : ref.alias,
  };
}

function validateSectionRename(story, secRef, newName) {
  const targetFilePath = secRef.targetFilePath;
  const oldSection = secRef.targetSection;
  if (asciiEq(newName, oldSection)) return;

  const targetFile = (story.files || []).find(f => f.filePath === targetFilePath);
  const existingSection = (targetFile?.sections || []).find(s =>
    s.name !== 'root' && !asciiEq(s.name, oldSection) && asciiEq(s.name, newName)
  );
  if (existingSection) {
    throw new Error(
      `Cannot rename section '${oldSection}' to '${newName}': section '${existingSection.name}' already exists in '${targetFilePath}'.`
    );
  }

  const existingDecl = (story.sectionReferences || []).find(r =>
    r.kind === 'declaration' &&
    r.targetFilePath === targetFilePath &&
    !asciiEq(r.targetSection, oldSection) &&
    asciiEq(r.targetSection, newName)
  );
  if (existingDecl) {
    throw new Error(
      `Cannot rename section '${oldSection}' to '${newName}': section '${existingDecl.targetSection}' already exists in '${targetFilePath}'.`
    );
  }

  const existingRef = (story.sectionReferences || []).find(r =>
    r.kind !== 'declaration' &&
    r.targetFilePath === targetFilePath &&
    !asciiEq(r.targetSection, oldSection) &&
    asciiEq(r.targetSection, newName)
  );
  if (existingRef) {
    throw new Error(
      `Cannot rename section '${oldSection}' to '${newName}': '${existingRef.filePath}' already references section '${existingRef.targetSection}' in '${targetFilePath}'.`
    );
  }
}

function validateSpeakerRename(story, spkRef, newAlias, matches) {
  const oldAlias = spkRef.alias;
  if (newAlias === oldAlias) return;

  const allRefs = story.speakerReferences || [];
  const speakers = story.speakers || [];
  const matchSet = new Set(matches);
  const declFile = spkRef.declarationFilePath || null;
  const declLine = spkRef.declarationLine || 0;
  const isDeclared = Boolean(declFile && declLine > 0);
  const isProjectSpeaker = isDeclared && declFile === '_project.ktr';

  const hasLocalDeclaration = (filePath, alias, excludeLine = 0) =>
    allRefs.some(r =>
      r.isDeclaration &&
      r.filePath === filePath &&
      r.alias === alias &&
      r.line !== excludeLine
    ) ||
    (filePath === story.current && speakers.some(s =>
      !s.inherited &&
      s.filePath === filePath &&
      s.line !== excludeLine &&
      (s.id === alias || (s.aliases || []).includes(alias))
    ));

  const hasProjectDeclaration = (alias, excludeLine = 0) =>
    allRefs.some(r =>
      r.isDeclaration &&
      r.filePath === '_project.ktr' &&
      r.alias === alias &&
      r.line !== excludeLine
    ) ||
    speakers.some(s =>
      s.filePath === '_project.ktr' &&
      s.line !== excludeLine &&
      (s.id === alias || (s.aliases || []).includes(alias))
    );

  if (isProjectSpeaker) {
    if (hasProjectDeclaration(newAlias, declLine)) {
      throw new Error(
        `Cannot rename speaker '${oldAlias}' to '${newAlias}': speaker alias '${newAlias}' is already declared in '_project.ktr'.`
      );
    }
    const affectedFiles = new Set(matches.map(item => item.filePath));
    for (const filePath of affectedFiles) {
      if (filePath === '_project.ktr') continue;
      if (hasLocalDeclaration(filePath, newAlias)) {
        throw new Error(
          `Cannot rename speaker '${oldAlias}' to '${newAlias}': local speaker '${newAlias}' in '${filePath}' would shadow the renamed speaker from '_project.ktr' and capture its references.`
        );
      }
      const existingInFile = allRefs.find(r =>
        r.filePath === filePath &&
        !r.isDeclaration &&
        r.alias === newAlias &&
        !matchSet.has(r)
      );
      if (existingInFile) {
        throw new Error(
          `Cannot rename speaker '${oldAlias}' to '${newAlias}': '${filePath}' already references speaker '${newAlias}'.`
        );
      }
    }
    const capturedUndeclared = allRefs.find(r =>
      !r.isDeclaration &&
      !r.declarationFilePath &&
      r.alias === newAlias &&
      !matchSet.has(r)
    );
    if (capturedUndeclared) {
      throw new Error(
        `Cannot rename speaker '${oldAlias}' to '${newAlias}': renaming speaker from '_project.ktr' would capture undeclared speaker reference '${newAlias}' in '${capturedUndeclared.filePath}'.`
      );
    }
    return;
  }

  if (isDeclared) {
    if (hasLocalDeclaration(declFile, newAlias, declLine)) {
      throw new Error(
        `Cannot rename speaker '${oldAlias}' to '${newAlias}': speaker alias '${newAlias}' is already declared in '${declFile}'.`
      );
    }
    const capturedRef = allRefs.find(r =>
      r.filePath === declFile &&
      !r.isDeclaration &&
      r.alias === newAlias &&
      !matchSet.has(r)
    );
    if (capturedRef) {
      if (capturedRef.declarationFilePath === '_project.ktr') {
        throw new Error(
          `Cannot rename speaker '${oldAlias}' to '${newAlias}': local declaration in '${declFile}' would capture references to speaker '${newAlias}' inherited from '_project.ktr'.`
        );
      }
      if (!capturedRef.declarationFilePath) {
        throw new Error(
          `Cannot rename speaker '${oldAlias}' to '${newAlias}': local declaration in '${declFile}' would capture undeclared speaker references to '${newAlias}'.`
        );
      }
      throw new Error(
        `Cannot rename speaker '${oldAlias}' to '${newAlias}': '${declFile}' already references speaker '${newAlias}'.`
      );
    }
    if (hasProjectDeclaration(newAlias)) {
      throw new Error(
        `Cannot rename speaker '${oldAlias}' to '${newAlias}': speaker alias '${newAlias}' is already inherited from '_project.ktr' in '${declFile}'.`
      );
    }
    return;
  }

  const scopeFile = spkRef.filePath;
  if (hasLocalDeclaration(scopeFile, newAlias)) {
    throw new Error(
      `Cannot rename speaker '${oldAlias}' to '${newAlias}': speaker alias '${newAlias}' is already declared in '${scopeFile}'.`
    );
  }
  if (hasProjectDeclaration(newAlias)) {
    throw new Error(
      `Cannot rename speaker '${oldAlias}' to '${newAlias}': speaker alias '${newAlias}' is already inherited from '_project.ktr' in '${scopeFile}'.`
    );
  }
  const existingUse = allRefs.find(r =>
    r.filePath === scopeFile &&
    !r.isDeclaration &&
    r.alias === newAlias &&
    !matchSet.has(r)
  );
  if (existingUse) {
    throw new Error(
      `Cannot rename speaker '${oldAlias}' to '${newAlias}': '${scopeFile}' already uses speaker '${newAlias}'.`
    );
  }
}

function provideRenameEditsForDocument(doc, position, newName, story, projectFolderUri, vs = vscode) {
  const symbol = findSymbolAtPosition(story, position);
  if (!symbol) return null;
  const trimmed = String(newName || '').trim();
  if (symbol.kind === 'section') {
    if (!isValidSectionRename(trimmed)) {
      throw new Error(`Invalid section name '${newName}'.`);
    }
  } else if (symbol.ref.speakerId && symbol.ref.alias === symbol.ref.speakerId) {
    if (!isValidSpeakerIdRename(trimmed)) {
      throw new Error(`Invalid speaker alias '${newName}'. Use ASCII letters, digits, '_' or '-'.`);
    }
  } else if (!trimmed || /[:：\r\n]/.test(trimmed)) {
    throw new Error(`Invalid speaker name '${newName}'.`);
  }

  const matches = symbol.kind === 'section'
    ? matchingSectionReferences(story, symbol.ref)
    : matchingSpeakerReferences(story, symbol.ref);
  if (!matches.length) return null;

  if (symbol.kind === 'section') {
    validateSectionRename(story, symbol.ref, trimmed);
  } else {
    validateSpeakerRename(story, symbol.ref, trimmed, matches);
  }

  const resolvedEdits = [];
  for (const item of matches) {
    const uri = resolveFileUri(doc, item.filePath, story, projectFolderUri, vs);
    if (!uri) {
      throw new Error(`Cannot resolve file '${item.filePath}' for rename.`);
    }
    resolvedEdits.push({
      filePath: item.filePath,
      uri,
      range: rangeFromSpan(item.line, item.column, item.endColumn, vs),
    });
  }

  const targetFiles = new Set(resolvedEdits.map(entry => entry.filePath));
  const isCrossFile = targetFiles.size > 1 || resolvedEdits.some(entry => entry.filePath !== story.current);
  const oldName = symbol.kind === 'section' ? symbol.ref.targetSection : symbol.ref.alias;
  const kindLabel = symbol.kind === 'section' ? 'section' : 'speaker';
  const previewMetadata = isCrossFile
    ? {
      needsConfirmation: true,
      label: `Rename ${kindLabel} '${oldName}' to '${trimmed}'`,
      description: `Updates ${resolvedEdits.length} references across ${targetFiles.size} file${targetFiles.size === 1 ? '' : 's'}`,
    }
    : undefined;

  const edit = new vs.WorkspaceEdit();
  for (const entry of resolvedEdits) {
    if (previewMetadata) {
      edit.replace(entry.uri, entry.range, trimmed, previewMetadata);
    } else {
      edit.replace(entry.uri, entry.range, trimmed);
    }
  }
  return edit;
}

function isProjectDeclaration(uri, folder, workspace) {
  if (workspace.getWorkspaceFolder(uri)?.uri.toString() !== folder.uri.toString()) return false;
  const relativePath = path.posix.relative(folder.uri.path, uri.path);
  const segments = relativePath.split('/');
  return segments.pop() === 'ktory.tags.json' &&
    segments.every(segment => !generatedDirectoryNames.has(segment.toLowerCase()));
}

async function findDeclarationFiles(folder, workspace, RelativePattern) {
  const uris = await workspace.findFiles(new RelativePattern(folder, declarationGlob), generatedGlob);
  return uris.filter(uri => isProjectDeclaration(uri, folder, workspace));
}

function toVsDiagnostic(item, document) {
  const line = Math.max(0, Math.min(document.lineCount - 1, (item.line || 1) - 1));
  const lineText = document.lineAt(line).text;
  const col = Math.max(0, Math.min(lineText.length, (item.column || 1) - 1));
  const endLine = Math.max(line, Math.min(document.lineCount - 1, (item.endLine || item.line || 1) - 1));
  const endLineText = document.lineAt(endLine).text;
  const endCol = item.endColumn > 0
    ? Math.max(col, Math.min(endLineText.length, item.endColumn - 1))
    : endLineText.length;

  const range = new vscode.Range(new vscode.Position(line, col), new vscode.Position(endLine, Math.max(col + 1, endCol)));

  let severity = vscode.DiagnosticSeverity.Error;
  if (item.severity === 2) severity = vscode.DiagnosticSeverity.Warning;
  else if (item.severity === 3) severity = vscode.DiagnosticSeverity.Information;
  else if (item.severity === 4) severity = vscode.DiagnosticSeverity.Hint;

  const diagnostic = new vscode.Diagnostic(range, item.message, severity);
  if (item.code) diagnostic.code = item.code;
  diagnostic.source = 'Ktory';
  return diagnostic;
}

function isLegacySyntaxFix(item) {
  return item.fix && (item.code === 'KTR_E014' || item.code === 'KTR_E015');
}

function rewriteAllLegacySyntax(source, diagnostics, lint) {
  const notices = new Set();
  for (;;) {
    const fixes = diagnostics.filter(isLegacySyntaxFix).map(item => item.fix);
    if (fixes.length === 0) break;

    const lineStarts = [0];
    for (const newline of source.matchAll(/\r\n|\r|\n/g)) {
      lineStarts.push(newline.index + newline[0].length);
    }
    const edits = fixes.map(fix => ({
      ...fix,
      start: lineStarts[fix.line - 1] + fix.column - 1,
      end: lineStarts[fix.endLine - 1] + fix.endColumn - 1
    })).sort((left, right) => left.start - right.start || right.end - left.end);

    let end = 0;
    const updated = [];
    for (const edit of edits) {
      // A guard may enclose another guard or legacy style. Re-lint those after moving its body.
      if (edit.start < end) continue;
      updated.push(source.slice(end, edit.start), edit.replacement);
      end = edit.end;
      if (edit.notice) notices.add(edit.notice);
    }
    updated.push(source.slice(end));
    const rewritten = updated.join('');
    if (rewritten === source) break;
    source = rewritten;
    diagnostics = lint(source);
  }
  return { source, notices };
}

function withFixNotices(title, notices) {
  const messages = [...notices].map(notice => vscode.l10n.t(notice));
  return messages.length ? `${title} (${messages.join(' ')})` : title;
}

function registerLinter(context, output, collectionName = 'ktory') {
  const diagnostics = vscode.languages.createDiagnosticCollection(collectionName);
  const declarationDiagnostics = vscode.languages.createDiagnosticCollection(`${collectionName}-declarations`);
  const { workspace } = vscode;
  const readerDir = path.join(context.extensionUri.fsPath, 'reader');
  const stage = stageCatalog(readerDir);
  const debounceTimers = new Map();
  const projects = new Map();
  const documents = new Map();
  let disposed = false;
  let defaultTagMetadata = null;

  function isKtoryDocument(doc) {
    if (!doc) return false;
    return doc.languageId === 'ktory' || /\.(ktr|ktory)$/i.test(doc.uri.path);
  }

  function scriptPath(uri, folder) {
    const relative = path.posix.relative(folder.uri.path, uri.path);
    if (!/\.ktr$/i.test(relative) || relative.startsWith('../') ||
        relative.split('/').some(part => generatedDirectoryNames.has(part.toLowerCase())) ||
        workspace.getWorkspaceFolder(uri)?.uri.toString() !== folder.uri.toString()) return null;
    return relative;
  }

  async function readStoryFiles(project) {
    const files = Object.create(null);
    const uris = await workspace.findFiles(new vscode.RelativePattern(project.folder, '**/*.[kK][tT][rR]'), generatedGlob);
    const realRoot = project.folder.uri.scheme === 'file' ? await fs.realpath(project.folder.uri.fsPath) : null;
    await Promise.all(uris.map(async uri => {
      const relative = scriptPath(uri, project.folder);
      if (!relative) return;
      try {
        if (realRoot && uri.scheme === 'file') {
          const where = path.relative(realRoot, await fs.realpath(uri.fsPath));
          if (where.startsWith('..' + path.sep) || where === '..' || path.isAbsolute(where)) return;
        }
        files[relative] = Buffer.from(await workspace.fs.readFile(uri)).toString('utf8');
      } catch (error) {
        if (error.code !== 'ENOENT' && error.code !== 'FileNotFound') throw error;
      }
    }));
    return files;
  }

  async function storyFiles(project) {
    project.stories ??= readStoryFiles(project).catch(error => {
      project.stories = undefined;
      throw error;
    });
    const files = { ...await project.stories };
    for (const doc of workspace.textDocuments) {
      const relative = scriptPath(doc.uri, project.folder);
      if (relative && !doc.isClosed) files[relative] = doc.getText();
    }
    return files;
  }

  async function inspectStory(doc, project, runtime) {
    if (!runtime.inspectProject) return null;
    if (project) {
      const current = scriptPath(doc.uri, project.folder);
      if (current) {
        const files = await storyFiles(project);
        files[current] = doc.getText();
        const isMultiFile = Object.keys(files).length > 1 || Object.hasOwn(files, '_project.ktr');
        return { current, sources: files, isMultiFile, ...runtime.inspectProject(files, current) };
      }
    }
    const current = path.posix.basename(doc.uri.path) || 'untitled.ktr';
    const files = { [current]: doc.getText() };
    return { current, sources: files, isMultiFile: false, ...runtime.inspectProject(files, current) };
  }

  async function ensureDocumentContext(doc) {
    const folder = workspace.getWorkspaceFolder(doc.uri);
    const project = projects.get(folder?.uri.toString());
    let state = documents.get(doc);
    if (!state || state.version !== doc.version || !state.story) {
      await runLint(doc);
      state = documents.get(doc);
    }
    let tagMetadata = project?.tagMetadata || defaultTagMetadata;
    if (!tagMetadata) {
      const runtime = await getLintRuntime(readerDir);
      defaultTagMetadata = runtime.inspectDeclarations?.(null) ?? { builtins: [], tags: [] };
      tagMetadata = project?.tagMetadata || defaultTagMetadata;
    }
    const tags = project?.hasDeclarations ? tagMetadata.tags : stage.tags;
    return { project, story: state?.story ?? null, tagMetadata: { ...tagMetadata, tags, animations: stage.animations } };
  }

  async function runLint(doc) {
    if (disposed || doc.isClosed || !isKtoryDocument(doc)) return;
    const version = doc.version;
    const folder = workspace.getWorkspaceFolder(doc.uri);
    const project = projects.get(folder?.uri.toString());
    const snapshot = project?.snapshot;
    let state = documents.get(doc);
    if (!state) {
      state = { version: -1 };
      documents.set(doc, state);
    }
    try {
      const [files, runtime] = await Promise.all([snapshot, getLintRuntime(readerDir)]);
      const storyRevision = project?.storyRevision;
      const story = await inspectStory(doc, project, runtime);
      const stageItems = await animationDiagnostics(story, project?.hasDeclarations
        ? { ...project.tagMetadata, animations: stage.animations } : stage, readerDir);
      if (disposed || doc.isClosed || documents.get(doc) !== state || doc.version !== version || project?.snapshot !== snapshot ||
          project?.storyRevision !== storyRevision ||
          projects.get(workspace.getWorkspaceFolder(doc.uri)?.uri.toString()) !== project) return;

      if (state.session === undefined) state.session = runtime.createLintSession?.() ?? null;
      const sameProject = state.project === project && state.snapshot === snapshot;
      if (state.version !== version || !sameProject) {
        if (state.session && sameProject && state.edit?.version === version) {
          const { line } = state.edit;
          state.items = state.session.editLine(line, doc.lineAt(line).text).diagnostics;
        } else if (state.session) {
          state.items = state.session.reset(doc.getText(), files).diagnostics;
        } else {
          const source = doc.getText();
          state.items = files && Object.keys(files).length
            ? runtime.lintWithProjectDeclarations(source, files).scriptDiagnostics
            : runtime.lint(source);
        }
        state.version = version;
        state.project = project;
        state.snapshot = snapshot;
        state.storyRevision = storyRevision;
        state.edit = undefined;
      }
      state.story = story;
      const items = story?.isMultiFile ? [
        ...state.items.filter(item => item.fix || (item.severity !== 1 && item.code !== 'KTR_W002' &&
          !(story.tagCheckDisabled && /^KTR_W0(?:0[789]|1[012])$/.test(item.code)))),
        ...story.diagnostics.filter(item => !item.filePath || item.filePath === story.current),
      ] : state.items;
      const vsDiagnostics = [...items, ...stageItems].map(item => toVsDiagnostic(item, doc));
      diagnostics.set(doc.uri, vsDiagnostics);
    } catch (err) {
      state.version = -1;
      state.edit = undefined;
      if (output) {
        output.appendLine(`[Ktory Linter] Error analyzing ${doc.uri.fsPath}: ${err.message || err}`);
      }
    }
  }

  async function loadProjectDeclarations(project) {
    const files = Object.create(null);
    const sources = new Map();
    const uris = await findDeclarationFiles(project.folder, workspace, vscode.RelativePattern);
    await Promise.all(uris.map(async uri => {
      const filePath = uri.scheme === 'file' ? uri.fsPath : uri.toString();
      const entry = { uri, lines: [''], diagnostics: [] };
      sources.set(filePath, entry);
      try {
        files[filePath] = Buffer.from(await workspace.fs.readFile(uri)).toString('utf8').replace(/^\uFEFF/, '');
        entry.lines = files[filePath].split(/\r\n|\n|\r/);
      } catch (error) {
        entry.diagnostics.push({ message: `Could not read declaration file: ${error.message}` });
      }
    }));

    if (Object.keys(files).length) {
      const result = await lintProject('', files, readerDir);
      for (const { path, diagnostic } of result.declarationDiagnostics) {
        sources.get(path).diagnostics.push(diagnostic);
      }
    }
    const tagMetadata = await inspectDeclarations(Object.keys(files).length ? files : null, readerDir);
    return { files, sources, tagMetadata };
  }

  function refreshProject(project) {
    const snapshot = loadProjectDeclarations(project).then(({ files, sources, tagMetadata }) => {
      if (project.snapshot !== snapshot) return files;
      project.tagMetadata = tagMetadata;
      project.hasDeclarations = Object.keys(files).length > 0;
      for (const uri of project.reportedUris) declarationDiagnostics.delete(uri);
      project.reportedUris = [];
      for (const { uri, lines, diagnostics: items } of sources.values()) {
        if (!items.length) continue;
        const document = { lineCount: lines.length, lineAt: line => ({ text: lines[line] }) };
        declarationDiagnostics.set(uri, items.map(item => toVsDiagnostic(item, document)));
        project.reportedUris.push(uri);
      }
      return files;
    }).catch(error => {
      output?.appendLine(`[Ktory Linter] Error loading declarations for ${project.folder.name}: ${error.message}`);
      return null;
    });
    project.snapshot = snapshot;
    for (const doc of workspace.textDocuments) {
      if (workspace.getWorkspaceFolder(doc.uri)?.uri.toString() === project.folder.uri.toString())
        scheduleLint(doc);
    }
  }

  function resetProjects() {
    for (const project of projects.values()) {
      project.snapshot = undefined;
      project.watcher.dispose();
      project.storyWatcher.dispose();
    }
    projects.clear();
    declarationDiagnostics.clear();
    for (const folder of workspace.workspaceFolders || []) {
      const watcher = workspace.createFileSystemWatcher(new vscode.RelativePattern(folder, declarationGlob));
      const storyWatcher = workspace.createFileSystemWatcher(new vscode.RelativePattern(folder, '**/*.[kK][tT][rR]'));
      const project = { folder, watcher, storyWatcher, storyRevision: 0, reportedUris: [] };
      const onChange = uri => {
        if (isProjectDeclaration(uri, folder, workspace)) refreshProject(project);
      };
      watcher.onDidCreate(onChange);
      watcher.onDidChange(onChange);
      watcher.onDidDelete(onChange);
      const onStoryChange = uri => {
        if (!scriptPath(uri, folder)) return;
        project.stories = undefined;
        refreshStoryDocuments(project);
      };
      storyWatcher.onDidCreate(onStoryChange);
      storyWatcher.onDidChange(onStoryChange);
      storyWatcher.onDidDelete(onStoryChange);
      projects.set(folder.uri.toString(), project);
      refreshProject(project);
    }
  }

  function refreshStoryDocuments(project) {
    project.storyRevision++;
    for (const doc of workspace.textDocuments) {
      if (!doc.isClosed && scriptPath(doc.uri, project.folder)) scheduleLint(doc);
    }
  }

  resetProjects();

  function scheduleLint(doc, delay = 300) {
    if (!isKtoryDocument(doc)) return;
    const uriStr = doc.uri.toString();
    if (debounceTimers.has(uriStr)) {
      clearTimeout(debounceTimers.get(uriStr));
    }
    if (delay <= 0) {
      debounceTimers.delete(uriStr);
      runLint(doc);
      return;
    }
    const timer = setTimeout(() => {
      debounceTimers.delete(uriStr);
      runLint(doc);
    }, delay);
    debounceTimers.set(uriStr, timer);
  }

  // Trigger on currently open documents
  if (Array.isArray(vscode.workspace.textDocuments)) {
    vscode.workspace.textDocuments.forEach(doc => {
      if (isKtoryDocument(doc)) scheduleLint(doc, 0);
    });
  }

  context.subscriptions.push(
    diagnostics,
    declarationDiagnostics,
    vscode.languages.registerDefinitionProvider({ language: 'ktory' }, {
      async provideDefinition(doc, position) {
        const { project, story } = await ensureDocumentContext(doc);
        if (!story) return;
        const hits = provideDefinitionForDocument(doc, position, story, project?.folder.uri ?? null, vscode);
        return hits.length ? hits : undefined;
      },
    }),
    vscode.languages.registerCompletionItemProvider({ language: 'ktory' }, {
      async provideCompletionItems(doc, position) {
        const { story, tagMetadata } = await ensureDocumentContext(doc);
        return provideCompletionItemsForDocument(doc, position, { story, tagMetadata }, vscode);
      },
    }, '.', '(', ',', ':', '/', '#', '='),
    vscode.languages.registerHoverProvider({ language: 'ktory' }, {
      async provideHover(doc, position) {
        const { story, tagMetadata } = await ensureDocumentContext(doc);
        return provideHoverForDocument(doc, position, { story, tagMetadata }, vscode);
      },
    }),
    vscode.languages.registerDocumentSymbolProvider({ language: 'ktory' }, {
      async provideDocumentSymbols(doc) {
        const { story } = await ensureDocumentContext(doc);
        return provideDocumentSymbolsForDocument(doc, story, vscode);
      },
    }),
    vscode.languages.registerReferenceProvider({ language: 'ktory' }, {
      async provideReferences(doc, position, refContext) {
        const { project, story } = await ensureDocumentContext(doc);
        if (!story) return [];
        return provideReferencesForDocument(
          doc,
          position,
          story,
          project?.folder.uri ?? null,
          refContext?.includeDeclaration !== false,
          vscode
        );
      },
    }),
    vscode.languages.registerRenameProvider({ language: 'ktory' }, {
      async prepareRename(doc, position) {
        const { story } = await ensureDocumentContext(doc);
        const prepared = prepareRenameForDocument(doc, position, story, vscode);
        if (!prepared) {
          throw new Error('Cannot rename this element.');
        }
        return prepared;
      },
      async provideRenameEdits(doc, position, newName) {
        const { project, story } = await ensureDocumentContext(doc);
        if (!story) return null;
        return provideRenameEditsForDocument(doc, position, newName, story, project?.folder.uri ?? null, vscode);
      },
    }),
    vscode.languages.registerCodeActionsProvider({ language: 'ktory' }, {
      async provideCodeActions(doc, range) {
        const state = documents.get(doc);
        if (state?.version !== doc.version) return [];
        const actions = state.items.flatMap(item => {
          if (!item.fix) return [];
          const diagnostic = toVsDiagnostic(item, doc);
          if (!range.intersection(diagnostic.range)) return [];
          const { line, column, endLine, endColumn, replacement, notice } = item.fix;
          const editRange = new vscode.Range(line - 1, column - 1, endLine - 1, endColumn - 1);
          const title = withFixNotices(vscode.l10n.t('Update Ktory syntax'), notice ? [notice] : []);
          const action = new vscode.CodeAction(title, vscode.CodeActionKind.QuickFix);
          action.diagnostics = [diagnostic];
          action.edit = new vscode.WorkspaceEdit();
          action.edit.replace(doc.uri, editRange, replacement);
          action.isPreferred = true;
          return [action];
        });

        const legacy = state.items.filter(isLegacySyntaxFix);
        if (legacy.length > 1 && actions.length > 0) {
          const version = doc.version;
          const source = doc.getText();
          const runtime = await getLintRuntime(readerDir);
          if (doc.isClosed || doc.version !== version) return [];
          const rewrite = rewriteAllLegacySyntax(source, legacy, text => runtime.lint(text));
          if (rewrite.source !== source) {
            const title = withFixNotices(vscode.l10n.t('Rewrite all legacy Ktory syntax'), rewrite.notices);
            const action = new vscode.CodeAction(title, vscode.CodeActionKind.QuickFix);
            action.diagnostics = legacy.map(item => toVsDiagnostic(item, doc));
            action.edit = new vscode.WorkspaceEdit();
            action.edit.replace(doc.uri, new vscode.Range(doc.positionAt(0), doc.positionAt(source.length)), rewrite.source);
            actions.push(action);
          }
        }
        return actions;
      },
    }, { providedCodeActionKinds: [vscode.CodeActionKind.QuickFix] }),
    workspace.onDidChangeWorkspaceFolders(() => {
      resetProjects();
      workspace.textDocuments.forEach(doc => scheduleLint(doc));
    }),
    { dispose() {
      disposed = true;
      for (const state of documents.values()) state.session?.dispose();
      documents.clear();
      for (const project of projects.values()) {
        project.snapshot = undefined;
        project.watcher.dispose();
        project.storyWatcher.dispose();
      }
      projects.clear();
      for (const timer of debounceTimers.values()) clearTimeout(timer);
      debounceTimers.clear();
    } },
    vscode.workspace.onDidOpenTextDocument(doc => scheduleLint(doc, 0)),
    vscode.workspace.onDidChangeTextDocument(event => {
      if (isKtoryDocument(event.document) && event.contentChanges.length) {
        const doc = event.document;
        const state = documents.get(doc);
        if (state) {
          const [change] = event.contentChanges;
          const line = change.range.start.line;
          const previous = state.edit || state;
          // Coalesce typing on one line even while the debounce timer is active.
          // Any other edit requires synchronizing the complete new document.
          state.edit = event.contentChanges.length === 1 && line === change.range.end.line &&
            !/[\r\n]/.test(change.text) && previous.version === doc.version - 1 &&
            (!state.edit || state.edit.line === line) ? { version: doc.version, line } : undefined;
        }
        scheduleLint(doc, 300);
        const project = projects.get(workspace.getWorkspaceFolder(doc.uri)?.uri.toString());
        if (project && scriptPath(doc.uri, project.folder)) refreshStoryDocuments(project);
      }
    }),
    vscode.workspace.onDidSaveTextDocument(doc => scheduleLint(doc, 0)),
    vscode.workspace.onDidCloseTextDocument(doc => {
      const uriStr = doc.uri.toString();
      if (debounceTimers.has(uriStr)) {
        clearTimeout(debounceTimers.get(uriStr));
        debounceTimers.delete(uriStr);
      }
      documents.get(doc)?.session?.dispose();
      documents.delete(doc);
      diagnostics.delete(doc.uri);
    })
  );

  function previewProject(doc) {
    const story = documents.get(doc)?.story;
    if (!story || !(Object.hasOwn(story.sources, '_project.ktr') ||
        story.definitions.some(link => link.filePath !== story.current))) return null;
    return { files: story.sources, entryPath: story.current === '_project.ktr' ? null : story.current };
  }

  return { diagnostics, runLint, scheduleLint, previewProject };
}

module.exports = {
  getLintRuntime,
  lintScript,
  lintProject,
  inspectDeclarations,
  stageCatalog,
  animationDiagnostics,
  createLintSession,
  findDeclarationFiles,
  toVsDiagnostic,
  rewriteAllLegacySyntax,
  provideCompletionItemsForDocument,
  provideHoverForDocument,
  provideDocumentSymbolsForDocument,
  provideDefinitionForDocument,
  provideReferencesForDocument,
  prepareRenameForDocument,
  provideRenameEditsForDocument,
  registerLinter
};
