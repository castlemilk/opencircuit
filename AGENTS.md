## Cuttlefish-only CI

Run CI, builds, tests, scheduled checks, packaging and releases on Cuttlefish. Prefer native Cuttlefish workflows. Where GitHub Actions orchestrates jobs, require an approved Cuttlefish-managed self-hosted runner for every job, including reusable workflows, matrices, templates and generated files. Never fall back to GitHub-hosted runners, even for public repositories or free minutes. Do not raise or remove spending caps.

Verify the project, runner labels, OS, architecture, toolchain, isolation and capacity before dispatch. Keep untrusted contributions off privileged rigs and preserve signing, approval and deployment boundaries. If no eligible rig is available, leave the job blocked and report the missing capability. Verify the actual runner and commit before reporting CI success.

## Look

Every colour, size, typeface, icon and the mark come from `web/design`. Read `web/design/README.md` before changing a page, the studio or the desktop app. Change `web/design/tokens.json`, run `node scripts/design-tokens.mjs`, and keep `node scripts/design-tokens.mjs --check` passing. A drawing of something that isn't built yet belongs in `web/design/ahead.js`.
