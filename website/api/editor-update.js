import betaFallback from '../updates/beta.json' with { type: 'json' };

const repo = 'Kutinana/Ktorium';
const packages = {
  darwin: 'macos-arm64.dmg',
  windows: 'windows-amd64-setup.exe',
  linux: 'linux-amd64.tar.gz',
};

// Ktorium sends "Ktorium/v… (darwin)" etc. Windows creates the release.
// macOS notarization and Linux verification can finish independently later.
function selectRelease(releases, channel, userAgent) {
  const platform = /^Ktorium\/\S+ \((darwin|windows|linux)\)$/.exec(userAgent)?.[1];
  const suffix = packages[platform] ?? packages.windows;
  for (const release of releases) {
    const tag = release.tag_name;
    if (release.draft || !release.published_at || release.prerelease !== (channel === 'beta')) continue;
    const match = /^v\d+\.\d+\.\d+(-[\da-zA-Z.-]+)?(\+[\da-zA-Z.-]+)?$/.exec(tag);
    if (!match || Boolean(match[1]) !== release.prerelease) continue;
    const ready = name => release.assets.some(asset =>
      asset.name === name && asset.state === 'uploaded' && asset.size > 0);
    if (!ready(`${channel}.json`) || !ready(`Ktorium-${tag}-${suffix}`)) continue;
    return {
      version: tag.slice(1),
      published: release.published_at.slice(0, 10),
      download: `https://github.com/${repo}/releases/tag/${tag}`,
    };
  }
}

// Share a single read-only GitHub request across platforms and channels.
let cached;
async function publicReleases() {
  if (!cached || cached.until <= Date.now()) {
    cached = {
      until: Date.now() + 300_000,
      data: fetch(`https://api.github.com/repos/${repo}/releases`, {
        headers: { Accept: 'application/vnd.github+json', 'User-Agent': 'Ktory-editor-updates' },
        signal: AbortSignal.timeout(4500),
      }).then(async response => {
        if (!response.ok) throw new Error(`GitHub returned ${response.status}`);
        return response.json();
      }).catch(error => {
        cached.until = Date.now() + 60_000;
        throw error;
      }),
    };
  }
  return cached.data;
}

export default async function update(req, res) {
  if (req.method !== 'GET' && req.method !== 'HEAD') {
    res.setHeader('Allow', 'GET, HEAD');
    return res.status(405).end();
  }
  const { channel } = req.query;
  if (channel !== 'beta' && channel !== 'stable') return res.status(404).end();
  res.setHeader('Vary', 'User-Agent');
  try {
    const feed = selectRelease(await publicReleases(), channel, req.headers['user-agent']);
    if (!feed) return res.status(404).end();
    res.setHeader('Cache-Control', 'public, max-age=0, s-maxage=300, stale-while-revalidate=300');
    return res.status(200).json(feed);
  } catch (error) {
    console.error('Ktorium release lookup failed', error.message);
    res.setHeader('Cache-Control', 'public, max-age=0, s-maxage=60');
    if (channel === 'beta') return res.status(200).json(betaFallback);
    return res.status(503).end();
  }
}
