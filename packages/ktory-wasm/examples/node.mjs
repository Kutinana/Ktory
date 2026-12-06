import { createKtoryWasm } from 'ktory-wasm';

const runtime = await createKtoryWasm();
const session = runtime.createSession();
try {
  const first = await session.start(': The lighthouse is quiet.\n: A light appears.');
  console.log(first.payload.content);
  const next = await session.step(first.presentationId, first.sessionId);
  console.log(next.payload.content);
} finally {
  session.dispose();
}
