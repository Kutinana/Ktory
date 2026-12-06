export * from './index.js';
import type { Diagnostic, KtorySession, WasmSource } from './index.js';

export function createReaderWasm(source?: WasmSource, samplesUrl?: string | URL): Promise<KtorySession & {
  getSamples(): Promise<Record<string, string>>;
  lintSample(script: string): Promise<Diagnostic[]>;
}>;
