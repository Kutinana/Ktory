let vscode;
try {
  vscode = require('vscode');
} catch {
  // Allow linter core logic to be tested in standard Node.js without vscode environment
}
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
let lintBridge = null;

async function getLintBridge(frameworkDir) {
  if (lintBridge) return lintBridge;
  if (!runtimePromise) {
    runtimePromise = (async () => {
      const dotnetJsPath = path.join(frameworkDir, 'dotnet.js');
      const configPath = path.join(frameworkDir, 'blazor.boot.json');
      const dotnetUrl = dotnetJsPath.startsWith('file:') ? dotnetJsPath : pathToFileURL(dotnetJsPath).href;
      const configUrl = configPath.startsWith('file:') ? configPath : pathToFileURL(configPath).href;
      const { dotnet } = await import(dotnetUrl);
      const runtime = await dotnet.withConfigSrc(configUrl).create();
      const exports = await runtime.getAssemblyExports('Ktory.Wasm');
      return exports.Ktory.Wasm.KtoryLinterBridge;
    })().catch(err => {
      runtimePromise = null;
      throw err;
    });
  }
  lintBridge = await runtimePromise;
  return lintBridge;
}

async function lintScript(script, frameworkDir) {
  const bridge = await getLintBridge(frameworkDir);
  const json = bridge.Lint(script);
  return JSON.parse(json);
}

async function lintProject(script, files, frameworkDir) {
  const bridge = await getLintBridge(frameworkDir);
  return JSON.parse(bridge.LintWithProjectDeclarations(script, JSON.stringify(files)));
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

function registerLinter(context, output, collectionName = 'ktory') {
  const diagnostics = vscode.languages.createDiagnosticCollection(collectionName);
  const declarationDiagnostics = vscode.languages.createDiagnosticCollection(`${collectionName}-declarations`);
  const { workspace } = vscode;
  const frameworkDir = path.join(context.extensionUri.fsPath, 'reader', '_framework');
  const debounceTimers = new Map();
  const projects = new Map();

  function isKtoryDocument(doc) {
    if (!doc) return false;
    return doc.languageId === 'ktory' || /\.(ktr|ktory)$/i.test(doc.uri.path);
  }

  async function runLint(doc) {
    if (!isKtoryDocument(doc)) return;
    const version = doc.version;
    const source = doc.getText();
    const folder = workspace.getWorkspaceFolder(doc.uri);
    const project = projects.get(folder?.uri.toString());
    const snapshot = project?.snapshot;
    try {
      const files = await snapshot;
      const items = files && Object.keys(files).length
        ? (await lintProject(source, files, frameworkDir)).scriptDiagnostics
        : await lintScript(source, frameworkDir);
      if (doc.isClosed || doc.version !== version || project?.snapshot !== snapshot ||
          projects.get(workspace.getWorkspaceFolder(doc.uri)?.uri.toString()) !== project) return;
      const vsDiagnostics = items.map(item => toVsDiagnostic(item, doc));
      diagnostics.set(doc.uri, vsDiagnostics);
    } catch (err) {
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
      const result = await lintProject('', files, frameworkDir);
      for (const { path, diagnostic } of result.declarationDiagnostics) {
        sources.get(path).diagnostics.push(diagnostic);
      }
    }
    return { files, sources };
  }

  function refreshProject(project) {
    const snapshot = loadProjectDeclarations(project).then(({ files, sources }) => {
      if (project.snapshot !== snapshot) return files;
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
    }
    projects.clear();
    declarationDiagnostics.clear();
    for (const folder of workspace.workspaceFolders || []) {
      const watcher = workspace.createFileSystemWatcher(new vscode.RelativePattern(folder, declarationGlob));
      const project = { folder, watcher, reportedUris: [] };
      const onChange = uri => {
        if (isProjectDeclaration(uri, folder, workspace)) refreshProject(project);
      };
      watcher.onDidCreate(onChange);
      watcher.onDidChange(onChange);
      watcher.onDidDelete(onChange);
      projects.set(folder.uri.toString(), project);
      refreshProject(project);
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
    workspace.onDidChangeWorkspaceFolders(() => {
      resetProjects();
      workspace.textDocuments.forEach(doc => scheduleLint(doc));
    }),
    { dispose() {
      for (const project of projects.values()) {
        project.snapshot = undefined;
        project.watcher.dispose();
      }
      projects.clear();
      for (const timer of debounceTimers.values()) clearTimeout(timer);
      debounceTimers.clear();
    } },
    vscode.workspace.onDidOpenTextDocument(doc => scheduleLint(doc, 0)),
    vscode.workspace.onDidChangeTextDocument(event => {
      if (isKtoryDocument(event.document) && event.contentChanges.length) {
        scheduleLint(event.document, 300);
      }
    }),
    vscode.workspace.onDidSaveTextDocument(doc => scheduleLint(doc, 0)),
    vscode.workspace.onDidCloseTextDocument(doc => {
      const uriStr = doc.uri.toString();
      if (debounceTimers.has(uriStr)) {
        clearTimeout(debounceTimers.get(uriStr));
        debounceTimers.delete(uriStr);
      }
      diagnostics.delete(doc.uri);
    })
  );

  return { diagnostics, runLint, scheduleLint };
}

module.exports = {
  getLintBridge,
  lintScript,
  lintProject,
  findDeclarationFiles,
  toVsDiagnostic,
  registerLinter
};
