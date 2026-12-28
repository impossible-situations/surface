# Surface

A page framework for Rust services: it checks HTML views against typed data when an app is built, and draws them on the server. This file is the map, not the record: it names where things live and otherwise stays still. Do not grow it with invariants, open questions, session notes, or a changelog of decisions.

## Where things live

- Overview: `README.md`; the `overview` skill sets its shape
- Setting up, which suite covers what, images and releases: `docs/development.md`
- Working method for a session lead: `docs/orchestration.md`
- Comment and test rubric: `docs/comments.md`
- Writing style, and the sweep before commit: `docs/writing.md`; the `prose-sweep` skill runs it
- Committing and opening a PR: the `pull-request` skill
- Writing views and handlers: the `surface` skill, which every new app gets as its `AGENTS.md`
- Choosing, changing and writing a component: the `surface-kit` skill
- Guides: `docs/components.md`, `docs/forms.md`, `docs/data.md`, `docs/pages.md`, `docs/releases.md` and `docs/wire.md`
- The mark, its motion, its colours and its typeface: `docs/brand.md`

```
surface/
  AGENTS.md · CLAUDE.md (symlink to AGENTS.md) · README.md · LICENSE
  Cargo.toml · Cargo.lock  legacy Rust workspace
  workspace.blood · package.lock  Blood workspace covering packages, apps and examples
  package.json             TypeScript, oxlint and oxfmt for the runtime, kit and apps
  Dockerfile.blood         multi-stage Linux build of the Blood workshop app
  .agents/skills/          overview · prose-sweep · pull-request · surface · surface-kit (.claude/skills links here)
  .github/workflows/       check · cost · release
  docs/                    brand · comments · components · data · development · forms · orchestration ·
                           pages · releases · wire · writing; brand/ has the mark's files and the brand book
  blood/
    packages/              surface · surface-view · surface-http · surface-brotli · surface-changes ·
                           surface-kit · surface-cdp · surface-cli · surface-bench · surface-test
    apps/                  site · pressure · workbench
    examples/              storefront · workshop · seating
  crates/                  original Rust reference workspace
  apps/                    original Rust site, pressure and workbench sources
  examples/                original Rust examples
  xtask/                   workspace tasks, including prebuilding the runtime and kit scripts
```

## Commands

From the repo root:

- `blood check` and `blood test`
- `surface-cli check`, `surface-cli new`, `surface-cli watch`, `surface-cli stamp`, `surface-cli draw-brand`, `surface-cli cut-font`
- `surface-test --bin-dir /tmp/blood-bin` runs HTTP, security, upload, drain, and headless Chrome CDP browser/layout/leak suites
- `surface-bench` measures cost, throughput (`--workers N`), stress, wire weight (`--weight`), and Chrome drawing (`--drawing`)
- `npm run format:check`, `npm run lint`, `npm run types`
- `actionlint`

## Conventions

- Comments and tests follow `docs/comments.md` — zero comments is the target, and a test holds behaviour, never a decision; sweep before committing.
- Prose follows `docs/writing.md`, from docs to commit bodies and replies: plain statements with the thing as their subject. Run the `prose-sweep` skill before committing, beside the comment sweep.
- One logical change per commit. Subject is `type:` plus an imperative that completes "If applied, this change will …", the act in its plain verb with its reason in the body — rubric: the `pull-request` skill.
- The framework names nothing in the kit, the blocks or an example.
- Example content is invented. Use no real company, product or person.
- Before adding complexity for a speculative or vanishingly unlikely race or security edge case, explain the concrete failure mode, likelihood, and complexity cost to the user and get their buy-in. Do not silently expand scope for theoretical robustness.
