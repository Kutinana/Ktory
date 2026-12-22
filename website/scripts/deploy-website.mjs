import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const SHA_PATTERN = /^[0-9a-f]{40}$/i;

export function sha256File(filePath) {
  return createHash('sha256').update(readFileSync(filePath)).digest('hex');
}

export async function fetchMainBranchSha({
  repository,
  githubToken,
  apiUrl = 'https://api.github.com',
  fetchImpl = fetch,
}) {
  if (!repository) {
    throw new Error('GITHUB_REPOSITORY is required to verify the current refs/heads/main tip.');
  }
  const url = `${apiUrl.replace(/\/$/, '')}/repos/${repository}/git/ref/heads/main`;
  const headers = {
    Accept: 'application/vnd.github+json',
    'User-Agent': 'ktory-website-deploy',
    'X-GitHub-Api-Version': '2022-11-28',
  };
  if (githubToken) {
    headers.Authorization = `Bearer ${githubToken}`;
  }
  const response = await fetchImpl(url, { headers });
  if (!response.ok) {
    const body = await response.text().catch(() => '');
    throw new Error(
      `Failed to resolve refs/heads/main tip from ${url} (HTTP ${response.status}): ${body.trim() || response.statusText}`,
    );
  }
  const payload = await response.json();
  const sha = payload?.object?.sha;
  if (typeof sha !== 'string' || !SHA_PATTERN.test(sha)) {
    throw new Error(`Unexpected refs/heads/main response from ${url}: missing valid commit SHA.`);
  }
  return sha.toLowerCase();
}

export function verifySealedArtifact({ artifactName, artifactPath, expectedSha256, githubSha }) {
  if (!githubSha || !SHA_PATTERN.test(githubSha)) {
    throw new Error(`Invalid or missing GITHUB_SHA: "${githubSha ?? ''}".`);
  }
  const expectedPrefix = `website-${githubSha}-`;
  if (!artifactName || !artifactName.startsWith(expectedPrefix)) {
    throw new Error(
      `Artifact "${artifactName ?? ''}" is not bound to verified commit ${githubSha} (expected prefix "${expectedPrefix}").`,
    );
  }
  if (!expectedSha256 || !/^[0-9a-f]{64}$/i.test(expectedSha256)) {
    throw new Error(`Invalid or missing WEBSITE_ARTIFACT_SHA256: "${expectedSha256 ?? ''}".`);
  }
  if (!artifactPath) {
    throw new Error('WEBSITE_ARTIFACT_PATH is required.');
  }
  const actualSha256 = sha256File(artifactPath);
  if (actualSha256.toLowerCase() !== expectedSha256.toLowerCase()) {
    throw new Error(
      `Verified artifact checksum mismatch for "${artifactName}": expected ${expectedSha256}, got ${actualSha256}.`,
    );
  }
  return actualSha256;
}

export function stagePrebuiltOutput({ artifactPath, vercelOrgId, vercelProjectId }) {
  const stageDir = mkdtempSync(path.join(tmpdir(), 'ktory-website-deploy-'));
  try {
    const vercelDir = path.join(stageDir, '.vercel');
    const outputDir = path.join(vercelDir, 'output');
    const staticDir = path.join(outputDir, 'static');
    mkdirSync(staticDir, { recursive: true });
    writeFileSync(
      path.join(vercelDir, 'project.json'),
      `${JSON.stringify({ orgId: vercelOrgId, projectId: vercelProjectId }, null, 2)}\n`,
    );
    writeFileSync(
      path.join(outputDir, 'config.json'),
      `${JSON.stringify({ version: 3 }, null, 2)}\n`,
    );
    execFileSync('tar', ['-xf', artifactPath, '-C', staticDir], { stdio: 'inherit' });
    return stageDir;
  } catch (error) {
    rmSync(stageDir, { recursive: true, force: true });
    throw error;
  }
}

function defaultRunDeploy({ stageDir, args, env }) {
  execFileSync('npx', ['--yes', 'vercel@69', ...args], {
    cwd: stageDir,
    env,
    stdio: 'inherit',
  });
}

export async function deployVerifiedWebsite({
  githubSha,
  repository,
  githubToken,
  githubApiUrl = 'https://api.github.com',
  artifactName,
  artifactPath,
  expectedSha256,
  vercelToken,
  vercelOrgId,
  vercelProjectId,
  fetchMainSha = fetchMainBranchSha,
  runDeploy = defaultRunDeploy,
  log = console.log,
  processEnv = process.env,
}) {
  verifySealedArtifact({ artifactName, artifactPath, expectedSha256, githubSha });

  const currentMainSha = await fetchMainSha({
    repository,
    githubToken,
    apiUrl: githubApiUrl,
  });
  if (currentMainSha.toLowerCase() !== githubSha.toLowerCase()) {
    log(
      `::notice::Skipping Vercel production deploy: verified commit ${githubSha} was superseded by refs/heads/main (${currentMainSha}).`,
    );
    return {
      deployed: false,
      reason: 'superseded',
      verifiedSha: githubSha,
      currentMainSha,
    };
  }

  const missingSecrets = [];
  if (!vercelToken) missingSecrets.push('VERCEL_TOKEN');
  if (!vercelOrgId) missingSecrets.push('VERCEL_ORG_ID');
  if (!vercelProjectId) missingSecrets.push('VERCEL_PROJECT_ID');
  if (missingSecrets.length > 0) {
    throw new Error(
      `Missing required production environment secret(s) for prebuilt Vercel deployment: ${missingSecrets.join(', ')}.`,
    );
  }

  const stageDir = stagePrebuiltOutput({ artifactPath, vercelOrgId, vercelProjectId });
  try {
    const args = [
      'deploy',
      '--prebuilt',
      '--prod',
      '--yes',
      '--meta',
      `githubCommitSha=${githubSha}`,
      '--meta',
      'githubCommitRef=main',
    ];
    const deployEnv = {
      ...processEnv,
      VERCEL_TOKEN: vercelToken,
      VERCEL_ORG_ID: vercelOrgId,
      VERCEL_PROJECT_ID: vercelProjectId,
    };
    await runDeploy({ stageDir, args, env: deployEnv, githubSha, artifactName });
    return {
      deployed: true,
      reason: 'deployed',
      verifiedSha: githubSha,
      currentMainSha,
    };
  } finally {
    rmSync(stageDir, { recursive: true, force: true });
  }
}

const isMain = process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url);

if (isMain) {
  try {
    await deployVerifiedWebsite({
      githubSha: process.env.GITHUB_SHA,
      repository: process.env.GITHUB_REPOSITORY,
      githubToken: process.env.GITHUB_TOKEN,
      githubApiUrl: process.env.GITHUB_API_URL || 'https://api.github.com',
      artifactName: process.env.WEBSITE_ARTIFACT_NAME,
      artifactPath: process.env.WEBSITE_ARTIFACT_PATH,
      expectedSha256: process.env.WEBSITE_ARTIFACT_SHA256,
      vercelToken: process.env.VERCEL_TOKEN,
      vercelOrgId: process.env.VERCEL_ORG_ID,
      vercelProjectId: process.env.VERCEL_PROJECT_ID,
    });
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    if (process.env.GITHUB_ACTIONS === 'true') {
      console.error(`::error::${message}`);
    } else {
      console.error(message);
    }
    process.exitCode = 1;
  }
}
