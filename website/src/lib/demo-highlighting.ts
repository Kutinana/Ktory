import tm from 'vscode-textmate';
import onig from 'vscode-oniguruma';
import tokenizerUrl from 'vscode-oniguruma/release/onig.wasm?url';
import grammar from '../../../src/Ktory.VSCode/syntaxes/ktory.tmLanguage.json';
import { createKtoryHighlighter } from '../../../src/Ktory.Highlighting/renderer.mjs';

export async function loadHighlighter() {
  const response = await fetch(tokenizerUrl);
  if (!response.ok) throw new Error(`Tokenizer unavailable (HTTP ${response.status})`);
  await onig.loadWASM(await response.arrayBuffer());
  return createKtoryHighlighter(tm, onig, grammar);
}
