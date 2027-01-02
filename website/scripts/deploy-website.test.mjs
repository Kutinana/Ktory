import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import path from 'node:path';
import test from 'node:test';
import { deployVerifiedWebsite, sha256File } from './deploy-website.mjs';

const WORKFLOW_PATH = new URL('../../.github/workflows/deploy-website.yml', import.meta.url);
const WORKFLOW_TEXT = readFileSync(WORKFLOW_PATH, 'utf8');

const SHA_CURRENT = '1111111111111111111111111111111111111111';
const SHA_SUPERSEDED = '2222222222222222222222222222222222222222';

function extractBlock(text, headerPattern, indent) {
  const lines = text.split('\n');
  const startIndex = lines.findIndex(line => headerPattern.test(line));
  assert.notEqual(startIndex, -1, `Could not find block matching ${headerPattern}`);
  const blockLines = [];
  for (let i = startIndex + 1; i < lines.length; i += 1) {
    const line = lines[i];
    if (line.trim() !== '' && !line.startsWith(' '.repeat(indent))) {
      break;
    }
    blockLines.push(line);
  }
  return blockLines.join('\n');
}

function extractYamlScalar(block, key, indent) {
  const lines = block.split('\n');
  const prefix = `${' '.repeat(indent)}${key}:`;
  const idx = lines.findIndex(line => line.startsWith(prefix));
  assert.notEqual(idx, -1, `Missing key "${key}" at indent ${indent}`);
  const rest = lines[idx].slice(prefix.length).trim();
  if (rest !== '>-' && rest !== '>' && rest !== '|-' && rest !== '|') {
    return rest;
  }
  const folded = [];
  for (let i = idx + 1; i < lines.length; i += 1) {
    const line = lines[i];
    if (line.trim() === '') continue;
    if (!line.startsWith(' '.repeat(indent + 2))) break;
    folded.push(line.trim());
  }
  return folded.join(' ');
}

function tokenizeExpression(expr) {
  const tokens = [];
  let i = 0;
  while (i < expr.length) {
    const ch = expr[i];
    if (/\s/.test(ch)) {
      i += 1;
      continue;
    }
    if (expr.startsWith('&&', i) || expr.startsWith('||', i) || expr.startsWith('==', i) || expr.startsWith('!=', i)) {
      tokens.push({ type: 'op', value: expr.slice(i, i + 2) });
      i += 2;
      continue;
    }
    if (ch === '(' || ch === ')') {
      tokens.push({ type: ch, value: ch });
      i += 1;
      continue;
    }
    if (ch === "'") {
      let end = i + 1;
      while (end < expr.length && expr[end] !== "'") end += 1;
      assert.equal(expr[end], "'", `Unterminated string literal in expression: ${expr}`);
      tokens.push({ type: 'string', value: expr.slice(i + 1, end) });
      i = end + 1;
      continue;
    }
    const identMatch = expr.slice(i).match(/^[A-Za-z_][A-Za-z0-9_.-]*/);
    assert.ok(identMatch, `Unexpected token at "${expr.slice(i)}" in expression: ${expr}`);
    tokens.push({ type: 'ident', value: identMatch[0] });
    i += identMatch[0].length;
  }
  return tokens;
}

function resolvePath(context, dotted) {
  return dotted.split('.').reduce((acc, part) => (acc == null ? undefined : acc[part]), context);
}

function evaluateGhaExpression(expr, context) {
  const tokens = tokenizeExpression(expr);
  let pos = 0;

  function peek() {
    return tokens[pos];
  }
  function consume() {
    const tok = tokens[pos];
    pos += 1;
    return tok;
  }

  function parseOr() {
    let left = parseAnd();
    while (peek()?.type === 'op' && peek().value === '||') {
      consume();
      const right = parseAnd();
      left = Boolean(left) || Boolean(right);
    }
    return left;
  }

  function parseAnd() {
    let left = parseEquality();
    while (peek()?.type === 'op' && peek().value === '&&') {
      consume();
      const right = parseEquality();
      left = Boolean(left) && Boolean(right);
    }
    return left;
  }

  function parseEquality() {
    let left = parsePrimary();
    while (peek()?.type === 'op' && (peek().value === '==' || peek().value === '!=')) {
      const op = consume().value;
      const right = parsePrimary();
      left = op === '==' ? left === right : left !== right;
    }
    return left;
  }

  function parsePrimary() {
    const tok = peek();
    assert.ok(tok, `Unexpected end of expression: ${expr}`);
    if (tok.type === '(') {
      consume();
      const val = parseOr();
      assert.equal(consume()?.type, ')', `Missing closing ')' in expression: ${expr}`);
      return val;
    }
    if (tok.type === 'string') {
      consume();
      return tok.value;
    }
    if (tok.type === 'ident') {
      consume();
      return resolvePath(context, tok.value);
    }
    assert.fail(`Unexpected token ${JSON.stringify(tok)} in expression: ${expr}`);
  }

  const result = parseOr();
  assert.equal(pos, tokens.length, `Unparsed trailing tokens in expression: ${expr}`);
  return Boolean(result);
}

function loadWorkflowContract() {
  const verifyBlock = extractBlock(WORKFLOW_TEXT, /^  verify:\s*$/, 4);
  const deployBlock = extractBlock(WORKFLOW_TEXT, /^  deploy:\s*$/, 4);
  const packageStepBlock = extractBlock(verifyBlock, /^      - name: Seal verified website artifact\s*$/, 8);
  const deployStepBlock = extractBlock(deployBlock, /^      - name: Deploy verified website artifact to Vercel\s*$/, 8);

  const packageIf = extractYamlScalar(packageStepBlock, 'if', 8);
  const deployNeeds = extractYamlScalar(deployBlock, 'needs', 4);
  const deployIf = extractYamlScalar(deployBlock, 'if', 4);
  const deployEnvironment = extractYamlScalar(deployBlock, 'environment', 4);

  return { verifyBlock, deployBlock, deployStepBlock, packageIf, deployNeeds, deployIf, deployEnvironment };
}

async function simulateWorkflowRun({
  eventName,
  ref,
  sha = SHA_CURRENT,
  mainTipSha = SHA_CURRENT,
  buildSucceeds = true,
}) {
  const contract = loadWorkflowContract();
  const tempDir = mkdtempSync(path.join(tmpdir(), 'ktory-workflow-sim-'));
  const deployCalls = [];
  const logs = [];

  try {
    const github = {
      event_name: eventName,
      ref,
      sha,
      repository: 'Kutinana/Ktory',
    };

    // 1. Run verify job
    const verifyResult = buildSucceeds ? 'success' : 'failure';
    const verifyOutputs = { artifact: '', sha256: '' };
    let artifactPath = null;

    if (verifyResult === 'success' && evaluateGhaExpression(contract.packageIf, { github })) {
      const distDir = path.join(tempDir, 'dist');
      mkdirSync(distDir, { recursive: true });
      writeFileSync(path.join(distDir, 'index.html'), `<!doctype html><title>Ktory ${sha}</title>\n`);
      artifactPath = path.join(tempDir, 'website.tar');
      execFileSync('tar', ['-C', distDir, '-cf', artifactPath, '.']);
      verifyOutputs.artifact = `website-${sha}-1`;
      verifyOutputs.sha256 = sha256File(artifactPath);
    }

    // 2. Evaluate deploy job gating (needs: [verify] + implicit success() + deploy.if)
    assert.equal(contract.deployNeeds, '[verify]');
    const needsSatisfied = verifyResult === 'success';
    const deployIfResult =
      needsSatisfied &&
      evaluateGhaExpression(contract.deployIf, {
        github,
        needs: { verify: { outputs: verifyOutputs } },
      });

    if (!deployIfResult) {
      return {
        verifyResult,
        deployJobRan: false,
        deployed: false,
        deployCalls,
        logs,
      };
    }

    // 3. Execute deploy step with mocked main-tip API and mocked Vercel deploy
    const outcome = await deployVerifiedWebsite({
      githubSha: sha,
      repository: github.repository,
      githubToken: 'mock-github-token',
      artifactName: verifyOutputs.artifact,
      artifactPath,
      expectedSha256: verifyOutputs.sha256,
      vercelToken: 'mock-vercel-token',
      vercelOrgId: 'team_mock',
      vercelProjectId: 'prj_mock',
      fetchMainSha: async () => mainTipSha,
      runDeploy: async ({ stageDir, args, env, githubSha, artifactName }) => {
        deployCalls.push({
          args,
          githubSha,
          artifactName,
          vercelToken: env.VERCEL_TOKEN,
          orgId: env.VERCEL_ORG_ID,
          projectId: env.VERCEL_PROJECT_ID,
          config: JSON.parse(readFileSync(path.join(stageDir, '.vercel', 'output', 'config.json'), 'utf8')),
          project: JSON.parse(readFileSync(path.join(stageDir, '.vercel', 'project.json'), 'utf8')),
          indexHtml: readFileSync(path.join(stageDir, '.vercel', 'output', 'static', 'index.html'), 'utf8'),
        });
      },
      log: message => logs.push(message),
    });

    return {
      verifyResult,
      deployJobRan: true,
      deployed: outcome.deployed,
      reason: outcome.reason,
      deployCalls,
      logs,
    };
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
}

test('deploy-website.yml aligns action versions with Ktory PR 1 and avoids branch-only deploy hooks', () => {
  const usesMatches = [...WORKFLOW_TEXT.matchAll(/^\s*-?\s*uses:\s*(\S+)/gm)].map(m => m[1]);
  assert.ok(usesMatches.includes('actions/checkout@v6'), 'expected actions/checkout@v6');
  assert.ok(usesMatches.includes('actions/setup-node@v7'), 'expected actions/setup-node@v7');
  assert.ok(usesMatches.includes('actions/upload-artifact@v7'), 'expected actions/upload-artifact@v7');
  assert.ok(usesMatches.includes('actions/download-artifact@v8'), 'expected actions/download-artifact@v8');
  assert.ok(usesMatches.includes('pnpm/action-setup@v4'), 'expected pnpm/action-setup@v4');
  assert.ok(!usesMatches.includes('actions/checkout@v4'), 'unexpected legacy actions/checkout@v4');
  assert.ok(!usesMatches.includes('actions/setup-node@v4'), 'unexpected legacy actions/setup-node@v4');
  assert.ok(!WORKFLOW_TEXT.includes('VERCEL_DEPLOY_HOOK'), 'branch-only deploy hook must not be used');
});

test('deploy-website.yml binds production environment and Vercel secrets to the deploy step only', () => {
  const contract = loadWorkflowContract();
  assert.equal(contract.deployEnvironment, 'production');
  assert.ok(!/^\s*environment:/m.test(contract.verifyBlock), 'verify job must not bind a deployment environment');
  assert.ok(!/\bsecrets\./.test(contract.verifyBlock), 'verify job must stay independent of secrets');

  const deployStepEnv = extractBlock(contract.deployStepBlock, /^        env:\s*$/, 10);
  assert.match(deployStepEnv, /^\s*VERCEL_TOKEN:\s*\$\{\{\s*secrets\.VERCEL_TOKEN\s*\}\}\s*$/m);
  assert.match(deployStepEnv, /^\s*VERCEL_ORG_ID:\s*\$\{\{\s*secrets\.VERCEL_ORG_ID\s*\}\}\s*$/m);
  assert.match(deployStepEnv, /^\s*VERCEL_PROJECT_ID:\s*\$\{\{\s*secrets\.VERCEL_PROJECT_ID\s*\}\}\s*$/m);

  const workflowWithoutDeployStep = WORKFLOW_TEXT.replace(contract.deployStepBlock, '');
  assert.ok(!workflowWithoutDeployStep.includes('VERCEL_TOKEN'), 'VERCEL_TOKEN must only be exposed to the deploy step');
  assert.ok(!workflowWithoutDeployStep.includes('VERCEL_ORG_ID'), 'VERCEL_ORG_ID must only be exposed to the deploy step');
  assert.ok(!workflowWithoutDeployStep.includes('VERCEL_PROJECT_ID'), 'VERCEL_PROJECT_ID must only be exposed to the deploy step');
});

test('non-main workflow_dispatch runs verification only and never deploys', async () => {
  const result = await simulateWorkflowRun({
    eventName: 'workflow_dispatch',
    ref: 'refs/heads/feature/experiment',
    sha: SHA_CURRENT,
    mainTipSha: SHA_CURRENT,
    buildSucceeds: true,
  });

  assert.equal(result.verifyResult, 'success');
  assert.equal(result.deployJobRan, false);
  assert.equal(result.deployed, false);
  assert.equal(result.deployCalls.length, 0);
});

test('pull_request runs verification only and never deploys', async () => {
  const result = await simulateWorkflowRun({
    eventName: 'pull_request',
    ref: 'refs/pull/3/merge',
    sha: SHA_CURRENT,
    mainTipSha: SHA_CURRENT,
    buildSucceeds: true,
  });

  assert.equal(result.verifyResult, 'success');
  assert.equal(result.deployJobRan, false);
  assert.equal(result.deployed, false);
  assert.equal(result.deployCalls.length, 0);
});

test('successful current main push deploys the exact verified prebuilt artifact', async () => {
  const result = await simulateWorkflowRun({
    eventName: 'push',
    ref: 'refs/heads/main',
    sha: SHA_CURRENT,
    mainTipSha: SHA_CURRENT,
    buildSucceeds: true,
  });

  assert.equal(result.verifyResult, 'success');
  assert.equal(result.deployJobRan, true);
  assert.equal(result.deployed, true);
  assert.equal(result.deployCalls.length, 1);

  const call = result.deployCalls[0];
  assert.equal(call.githubSha, SHA_CURRENT);
  assert.equal(call.artifactName, `website-${SHA_CURRENT}-1`);
  assert.deepEqual(call.config, { version: 3 });
  assert.deepEqual(call.project, { orgId: 'team_mock', projectId: 'prj_mock' });
  assert.equal(call.indexHtml, `<!doctype html><title>Ktory ${SHA_CURRENT}</title>\n`);
  assert.ok(call.args.includes('--prebuilt'));
  assert.ok(call.args.includes('--prod'));
  assert.ok(call.args.includes(`githubCommitSha=${SHA_CURRENT}`));
  assert.equal(call.vercelToken, 'mock-vercel-token');
  assert.ok(
    call.args.every(arg => !arg.includes('--token') && !arg.includes('mock-vercel-token')),
    'VERCEL_TOKEN must not be passed via CLI arguments',
  );
  assert.ok(
    result.logs.every(line => !line.includes('mock-vercel-token')),
    'VERCEL_TOKEN must not appear in logs',
  );
  assert.ok(!JSON.stringify(call.project).includes('mock-vercel-token'));
  assert.ok(!JSON.stringify(call.config).includes('mock-vercel-token'));
});

test('successful current main workflow_dispatch deploys the exact verified prebuilt artifact', async () => {
  const result = await simulateWorkflowRun({
    eventName: 'workflow_dispatch',
    ref: 'refs/heads/main',
    sha: SHA_CURRENT,
    mainTipSha: SHA_CURRENT,
    buildSucceeds: true,
  });

  assert.equal(result.verifyResult, 'success');
  assert.equal(result.deployJobRan, true);
  assert.equal(result.deployed, true);
  assert.equal(result.deployCalls.length, 1);
  assert.equal(result.deployCalls[0].githubSha, SHA_CURRENT);
});

test('failed build on main blocks deployment', async () => {
  const result = await simulateWorkflowRun({
    eventName: 'push',
    ref: 'refs/heads/main',
    sha: SHA_CURRENT,
    mainTipSha: SHA_CURRENT,
    buildSucceeds: false,
  });

  assert.equal(result.verifyResult, 'failure');
  assert.equal(result.deployJobRan, false);
  assert.equal(result.deployed, false);
  assert.equal(result.deployCalls.length, 0);
});

test('superseded SHA on main skips deployment cleanly without invoking deploy', async () => {
  const result = await simulateWorkflowRun({
    eventName: 'push',
    ref: 'refs/heads/main',
    sha: SHA_CURRENT,
    mainTipSha: SHA_SUPERSEDED,
    buildSucceeds: true,
  });

  assert.equal(result.verifyResult, 'success');
  assert.equal(result.deployJobRan, true);
  assert.equal(result.deployed, false);
  assert.equal(result.reason, 'superseded');
  assert.equal(result.deployCalls.length, 0);
  assert.ok(result.logs.some(line => line.includes(SHA_CURRENT) && line.includes(SHA_SUPERSEDED)));
});

test('rejects tampered artifact checksum before invoking deploy', async () => {
  const tempDir = mkdtempSync(path.join(tmpdir(), 'ktory-tamper-'));
  let deployCalled = false;
  try {
    const artifactPath = path.join(tempDir, 'website.tar');
    writeFileSync(artifactPath, 'corrupted-archive');
    await assert.rejects(
      deployVerifiedWebsite({
        githubSha: SHA_CURRENT,
        repository: 'Kutinana/Ktory',
        githubToken: 'mock-github-token',
        artifactName: `website-${SHA_CURRENT}-1`,
        artifactPath,
        expectedSha256: '0'.repeat(64),
        vercelToken: 'mock-vercel-token',
        vercelOrgId: 'team_mock',
        vercelProjectId: 'prj_mock',
        fetchMainSha: async () => SHA_CURRENT,
        runDeploy: async () => {
          deployCalled = true;
        },
      }),
      /checksum mismatch/i,
    );
    assert.equal(deployCalled, false);
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
});

test('missing production environment credentials stop deployment before CLI runs without leaking token', async () => {
  const tempDir = mkdtempSync(path.join(tmpdir(), 'ktory-missing-creds-'));
  try {
    const distDir = path.join(tempDir, 'dist');
    mkdirSync(distDir, { recursive: true });
    writeFileSync(path.join(distDir, 'index.html'), '<!doctype html><title>Ktory</title>\n');
    const artifactPath = path.join(tempDir, 'website.tar');
    execFileSync('tar', ['-C', distDir, '-cf', artifactPath, '.']);
    const expectedSha256 = sha256File(artifactPath);

    const cases = [
      {
        name: 'missing VERCEL_TOKEN',
        creds: { vercelToken: '', vercelOrgId: 'team_mock', vercelProjectId: 'prj_mock' },
        expectedMissing: ['VERCEL_TOKEN'],
      },
      {
        name: 'missing VERCEL_ORG_ID',
        creds: { vercelToken: 'super-secret-token', vercelOrgId: '', vercelProjectId: 'prj_mock' },
        expectedMissing: ['VERCEL_ORG_ID'],
      },
      {
        name: 'missing VERCEL_PROJECT_ID',
        creds: { vercelToken: 'super-secret-token', vercelOrgId: 'team_mock', vercelProjectId: '' },
        expectedMissing: ['VERCEL_PROJECT_ID'],
      },
      {
        name: 'missing all Vercel secrets',
        creds: { vercelToken: '', vercelOrgId: '', vercelProjectId: '' },
        expectedMissing: ['VERCEL_TOKEN', 'VERCEL_ORG_ID', 'VERCEL_PROJECT_ID'],
      },
    ];

    for (const testCase of cases) {
      let deployCalled = false;
      const logs = [];
      await assert.rejects(
        deployVerifiedWebsite({
          githubSha: SHA_CURRENT,
          repository: 'Kutinana/Ktory',
          githubToken: 'mock-github-token',
          artifactName: `website-${SHA_CURRENT}-1`,
          artifactPath,
          expectedSha256,
          ...testCase.creds,
          fetchMainSha: async () => SHA_CURRENT,
          runDeploy: async () => {
            deployCalled = true;
          },
          log: message => logs.push(message),
        }),
        error => {
          assert.match(error.message, /production environment/i, `${testCase.name}: error should mention production environment`);
          for (const secretName of testCase.expectedMissing) {
            assert.ok(error.message.includes(secretName), `${testCase.name}: error should mention ${secretName}`);
          }
          assert.ok(!error.message.includes('super-secret-token'), `${testCase.name}: error must not leak token value`);
          return true;
        },
      );
      assert.equal(deployCalled, false, `${testCase.name}: CLI must not run when credentials are missing`);
      assert.ok(logs.every(line => !line.includes('super-secret-token')), `${testCase.name}: logs must not leak token`);
    }
  } finally {
    rmSync(tempDir, { recursive: true, force: true });
  }
});
