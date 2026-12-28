import assert from 'node:assert/strict';
import { test } from 'node:test';
import fallback from '../updates/beta.json' with { type: 'json' };
import config from '../vercel.json' with { type: 'json' };

const win = 'windows-amd64-setup.exe';
const mac = 'macos-arm64.dmg';
const linux = 'linux-amd64.tar.gz';
function release(tag, downloads, prerelease = true) {
  const assets = [prerelease ? 'beta.json' : 'stable.json', ...downloads.map(name => `Ktorium-${tag}-${name}`)];
  return {
    tag_name: tag, prerelease, published_at: '2026-12-28T12:00:00Z',
    assets: assets.map(name => ({ name, size: 104, state: 'uploaded' })),
  };
}

async function request(handler, channel, platform = 'windows') {
  const rule = config.rewrites.find(r => r.source === `/editor/${channel}.json`);
  assert.equal(rule.destination, `/api/editor-update?channel=${channel}`);
  const res = {
    headers: {},
    setHeader(name, value) { this.headers[name] = value; },
    status(code) { this.code = code; return this; },
    json(feed) { this.body = feed; },
    end() {},
  };
  await handler({
    method: 'GET', query: { channel },
    headers: { 'user-agent': `Ktorium/v0.1.0-alpha.3 (${platform})` },
  }, res);
  assert.equal(res.headers.Vary, 'User-Agent');
  return res;
}

test('platforms update independently and each channel stays separate', async t => {
  const { default: handler } = await import('../api/editor-update.js?channels');
  const releases = [
    { ...release('v0.1.0-alpha.6', [win]), draft: true },
    release('v0.1.0-alpha.5', [win]),
    release('v0.1.0-alpha.4', [win, mac]),
    release('v0.1.0-alpha.3', [win, mac, linux]),
    release('v0.1.0', [win, mac, linux], false),
  ];
  releases[1].assets[0].state = 'starter';
  releases[2].assets[2].size = 0;
  const lookup = t.mock.method(globalThis, 'fetch', async () => Response.json(releases));
  assert.deepEqual((await request(handler, 'beta')).body, {
    version: '0.1.0-alpha.4', published: '2026-12-28',
    download: 'https://github.com/Kutinana/Ktorium/releases/tag/v0.1.0-alpha.4',
  });
  for (const platform of ['darwin', 'linux']) {
    assert.equal((await request(handler, 'beta', platform)).body.version, '0.1.0-alpha.3');
    assert.equal((await request(handler, 'stable', platform)).body.version, '0.1.0');
  }
  assert.equal(lookup.mock.callCount(), 1);
});

test('an unpublished stable release never points to an alpha', async t => {
  const { default: handler } = await import('../api/editor-update.js?prerelease');
  t.mock.method(globalThis, 'fetch', async () => Response.json([release('v0.1.0-alpha.3', [win])]));
  assert.equal((await request(handler, 'stable')).code, 404);
});

test('GitHub failures fall back to a verified beta and never cross channels', async t => {
  const { default: handler } = await import('../api/editor-update.js?offline');
  t.mock.method(globalThis, 'fetch', async () => new Response(null, { status: 403 }));
  t.mock.method(console, 'error', () => {});
  assert.deepEqual((await request(handler, 'beta')).body, fallback);
  assert.equal((await request(handler, 'stable')).code, 503);
});
