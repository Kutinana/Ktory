# Repository Agent Guidelines

## Website Verification

Run the same website verification commands used in `.github/workflows/deploy-website.yml` before pushing changes that affect the documentation site or its shared upstream assets.

### Prerequisites

- Node.js 22
- pnpm 10

### Local Commands

Install website dependencies:

```bash
pnpm --dir website install --frozen-lockfile
```

Build the site and run post-build verification checks:

```bash
pnpm --dir website build
```

Run the website deployment workflow tests:

```bash
node --test website/scripts/deploy-website.test.mjs
```

`pnpm --dir website build` runs `astro build`, `website/scripts/check-highlighting.mjs`, and `website/scripts/check-demo.mjs`. When local Rust/WASM build tools are not installed, `website/scripts/prepare-runtime.mjs` automatically downloads and SHA-256 verifies the pinned Reader WASM runtime matching CI. On `refs/heads/main`, `.github/workflows/deploy-website.yml` seals `website/dist` and deploys the verified prebuilt artifact to Vercel (`ktory-home`) in the `production` environment using `VERCEL_TOKEN`, `VERCEL_ORG_ID`, and `VERCEL_PROJECT_ID` after confirming `refs/heads/main` has not advanced past the verified commit SHA.

### Paths Covered by Website CI

Run the commands above whenever you modify any of the following paths:

- `website/**`
- `src/Ktory.Highlighting/**`
- `src/Ktory.VSCode/syntaxes/ktory.tmLanguage.json`
- `src/Ktory.Reader/wwwroot/inline-text.mjs`
- `packages/ktory-wasm/**`
- `scripts/reader-assets.mjs`
- `.github/workflows/deploy-website.yml`
