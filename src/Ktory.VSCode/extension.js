const vscode = require('vscode');
const fs = require('node:fs');
const path = require('node:path');

const { registerLinter } = require('./linter.js');

function escapeAttribute(value) {
  return String(value).replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
}

function l10nText(message, ...args) {
  if (vscode.l10n && typeof vscode.l10n.t === 'function') {
    return vscode.l10n.t(message, ...args);
  }
  return message;
}

function getEffectiveUiLocale() {
  const config = vscode.workspace.getConfiguration('ktory');
  const configured = config.get('preview.uiLanguage', 'auto');
  if (configured && configured !== 'auto') {
    return configured.toLowerCase();
  }
  const lang = (vscode.env.language || 'en').toLowerCase();
  if (lang.startsWith('zh')) return 'zh-cn';
  if (lang.startsWith('ja')) return 'ja';
  return 'en';
}

function previewHtml(webview, extensionUri) {
  const readerUri = vscode.Uri.joinPath(extensionUri, 'reader');
  const resource = (...parts) => escapeAttribute(webview.asWebviewUri(vscode.Uri.joinPath(extensionUri, ...parts)).toString());
  const csp = escapeAttribute(webview.cspSource);
  const uiLocale = getEffectiveUiLocale();
  let html = fs.readFileSync(vscode.Uri.joinPath(readerUri, 'index.html').fsPath, 'utf8');
  // No CDN, server or second copy of the reader UI. All runtime assets ship in the VSIX.
  html = html.replace(/<meta\b[^>]*http-equiv="Content-Security-Policy"[^>]*>\s*/i, '');
  html = html.replace(/<link\b[^>]*href="https:[^>]*>/g, '');
  html = html.replace(/<script\b[^>]*\bdata-standalone\b[^>]*>[\s\S]*?<\/script>\s*/g, '');
  html = html.replace(/<script>[\s\S]*?<\/script>/g, '');
  html = html.replace(/\b(src|href)="(app\.js|reader-editor\.(?:js|css)|style\.css|web-stage\/stage\.css|favicon\.png|ktory_logo\.webp|editor-highlighting\.mjs|highlighting\/[\w.-]+)"/g,
    (_, attribute, file) => `${attribute}="${resource('reader', file)}"`);
  html = html.replace(/<html\b[^>]*>/, `<html lang="${escapeAttribute(uiLocale)}">`);
  html = html.replace('<head>', `<head>
    <meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src ${csp} data:; style-src ${csp} 'unsafe-inline'; font-src ${csp}; script-src ${csp} 'wasm-unsafe-eval'; connect-src ${csp}; worker-src 'none';">
    <script src="${resource('webview.js')}" data-ui-locale="${escapeAttribute(uiLocale)}"></script>`);
  // Load host styles after the shared stylesheet.
  html = html.replace('</head>', `<link rel="stylesheet" href="${resource('webview.css')}"></head>`);
  return html;
}

function activate(context) {
  let panel;
  let document;
  let ready = false;
  let revision = 0;
  let lastEvent;
  let disposed = false;
  const output = vscode.window.createOutputChannel(l10nText('Ktory Preview'));
  const linter = registerLinter(context, output, 'ktory');
  const diagnostics = linter.diagnostics;

  async function sendDocument() {
    if (!panel || !document || !ready) return;
    if (document.isClosed && document.uri.scheme === 'untitled') {
      vscode.window.showInformationMessage(
        l10nText('The unsaved source document is closed. Open a .ktr document to start another preview.')
      );
      return;
    }
    // Reopen by URI so a closed editor, Save As or external edit cannot leave a stale buffer.
    const sourceUri = document.uri;
    const targetPanel = panel;
    const targetRevision = ++revision;
    const latest = await vscode.workspace.openTextDocument(sourceUri);
    if (disposed || panel !== targetPanel || revision !== targetRevision || document.uri.toString() !== sourceUri.toString()) return;
    document = latest;
    await linter.runLint(document);
    if (disposed || panel !== targetPanel || revision !== targetRevision || latest.isClosed) return;
    await panel.webview.postMessage({
      type: 'document', revision: targetRevision, uri: document.uri.toString(),
      name: path.posix.basename(document.uri.path), version: document.version,
      dirty: document.isDirty, text: document.getText(), project: linter.previewProject(document)
    });
  }

  async function openPreview(uri) {
    const candidate = uri || vscode.window.activeTextEditor?.document.uri || document?.uri;
    if (!candidate) {
      vscode.window.showInformationMessage(l10nText('Open a .ktr file before starting Ktory Preview.'));
      return;
    }
    const next = await vscode.workspace.openTextDocument(candidate);
    if (next.languageId !== 'ktory' && !/\.(ktr|ktory)$/i.test(next.uri.path)) {
      vscode.window.showInformationMessage(l10nText('Ktory Preview reads .ktr and .ktory documents.'));
      return;
    }
    document = next;
    if (panel) {
      panel.reveal(vscode.ViewColumn.Beside, true);
      await sendDocument();
      return;
    }
    panel = vscode.window.createWebviewPanel('ktory.preview', l10nText('Ktory Preview'),
      { viewColumn: vscode.ViewColumn.Beside, preserveFocus: true }, {
        enableScripts: true, retainContextWhenHidden: true,
        localResourceRoots: [context.extensionUri], enableCommandUris: false
      });
    const thisPanel = panel;
    let mirror;
    let resyncRequested = false;
    const receiver = thisPanel.webview.onDidReceiveMessage(async message => {
      if (panel !== thisPanel || !message || typeof message.type !== 'string') return;
      if (message.type === 'log') {
        output.appendLine(String(message.message));
        console.log(`[Ktory Preview] ${message.message}`);
      } else if (message.type === 'ready') {
        ready = true;
        await sendDocument();
      } else if (message.type === 'reload') {
        await sendDocument();
      } else if (message.type === 'reveal' && document) {
        await vscode.window.showTextDocument(document, { viewColumn: vscode.ViewColumn.One });
      } else if (message.type === 'state' || message.type === 'error') {
        if (message.changes) {
          mirror ??= import(require('node:url').pathToFileURL(
            path.join(context.extensionPath, 'reader', 'ktory-wasm.js')).href)
            .then(module => new module.SessionChanges());
          const session = await mirror;
          if (panel !== thisPanel) return;
          for (const packet of message.changes) {
            if (packet.changes?.reset) resyncRequested = false;
            if (resyncRequested) continue;
            try { message.snapshot = session.apply(packet); }
            catch (error) {
              if (error.code !== 'SESSION') throw error;
              resyncRequested = true;
              await thisPanel.webview.postMessage({ type: 'resync' });
              return;
            }
          }
          delete message.changes;
          if (resyncRequested || !message.snapshot) return;
        }
        if (message.revision !== revision && !(message.type === 'error' && !ready)) return;
        lastEvent = message;
        if (message.type === 'error' && document) {
          // Only attach a diagnostic to the exact version that was read.
          if (message.version !== document.version) return;
          await linter.runLint(document);
          if (!diagnostics.get(document.uri)?.length) {
            const match = String(message.message).match(/Line: (\d+), Column: (\d+)/);
            if (match) {
              const line = Math.max(0, Math.min(document.lineCount - 1, Number(match[1]) - 1));
              const start = new vscode.Position(line, Math.max(0, Number(match[2]) - 1));
              const diagnostic = new vscode.Diagnostic(new vscode.Range(start, document.lineAt(line).range.end),
                String(message.message), vscode.DiagnosticSeverity.Error);
              diagnostic.source = 'Ktory Core';
              diagnostics.set(document.uri, [diagnostic]);
            }
          }
        }
      }
    });
    thisPanel.onDidDispose(() => {
      receiver.dispose();
      if (panel === thisPanel) {
        panel = undefined; ready = false; lastEvent = undefined; revision++;
      }
    });
    thisPanel.webview.html = previewHtml(thisPanel.webview, context.extensionUri);
  }

  context.subscriptions.push(
    vscode.commands.registerCommand('ktory.openPreview', openPreview),
    vscode.commands.registerCommand('ktory.reloadPreview', () => panel ? sendDocument() : openPreview()),
    vscode.workspace.onDidChangeConfiguration(event => {
      if (event.affectsConfiguration('ktory.preview.uiLanguage') && panel) {
        panel.webview.postMessage({ type: 'ui-locale', locale: getEffectiveUiLocale() });
      }
    }),
    vscode.workspace.onDidChangeTextDocument(event => {
      if (document?.uri.toString() !== event.document.uri.toString() || !event.contentChanges.length) return;
      document = event.document;
      panel?.webview.postMessage({ type: 'changed', version: document.version });
    }),
    { dispose: () => { disposed = true; panel?.dispose(); output.dispose(); } }
  );
  // The integration suite uses the same message channel as the actual panel.
  return { get panel() { return panel; }, get lastEvent() { return lastEvent; }, diagnostics, linter };
}

module.exports = { activate, previewHtml, getEffectiveUiLocale };
