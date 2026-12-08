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
  const readerDir = path.join(context.extensionUri.fsPath, 'reader');
  const debounceTimers = new Map();
  const projects = new Map();
  const documents = new Map();
  let disposed = false;

  function isKtoryDocument(doc) {
    if (!doc) return false;
    return doc.languageId === 'ktory' || /\.(ktr|ktory)$/i.test(doc.uri.path);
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
      if (disposed || doc.isClosed || documents.get(doc) !== state || doc.version !== version || project?.snapshot !== snapshot ||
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
        state.edit = undefined;
      }
      const vsDiagnostics = state.items.map(item => toVsDiagnostic(item, doc));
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
    vscode.languages.registerCodeActionsProvider({ language: 'ktory' }, {
      provideCodeActions(doc, range) {
        const state = documents.get(doc);
        if (state?.version !== doc.version) return [];
        return state.items.flatMap(item => {
          if (!item.fix) return [];
          const diagnostic = toVsDiagnostic(item, doc);
          if (!range.intersection(diagnostic.range)) return [];
          const { line, column, endLine, endColumn, replacement } = item.fix;
          const editRange = new vscode.Range(line - 1, column - 1, endLine - 1, endColumn - 1);
          const action = new vscode.CodeAction(vscode.l10n.t('Update Ktory syntax'), vscode.CodeActionKind.QuickFix);
          action.diagnostics = [diagnostic];
          action.edit = new vscode.WorkspaceEdit();
          action.edit.replace(doc.uri, editRange, replacement);
          action.isPreferred = true;
          return [action];
        });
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

  return { diagnostics, runLint, scheduleLint };
}

module.exports = {
  getLintRuntime,
  lintScript,
  lintProject,
  createLintSession,
  findDeclarationFiles,
  toVsDiagnostic,
  registerLinter
};
