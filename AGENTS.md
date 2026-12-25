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
  Cargo.toml · Cargo.lock  one workspace; rust-toolchain.toml, deny.toml and .cargo/ apply to every crate
  pyproject.toml           Python dev dependencies and ruff rules
  package.json             TypeScript, oxlint and oxfmt for the runtime, kit and apps
  Dockerfile               static musl builds of the site and the workshop example, each on scratch
  .agents/skills/          overview · prose-sweep · pull-request · surface · surface-kit (.claude/skills links here)
  .github/workflows/       check · cost · release
  docs/                    brand · comments · components · data · development · forms · orchestration ·
                           pages · releases · wire · writing; brand/ has the mark's files and the brand book
  crates/
    surface/               the server, the build, the checker's commands; runtime/ is the browser's side
    surface-view/          the view language
    surface-derive/        #[derive(Model)]
    surface-kit/           kit/ has the components, blocks/ has page frames made of them
    surface-changes/       tells every copy of an app what changed (memory, Postgres and Valkey)
    cargo-surface/         the `cargo surface` command; template/ is the starter app, skills/ the two shipped skills
  apps/
    site/                  the public site, and the bar over every example
    pressure/              an app for testing streams, guesses, races and long lists
    workbench/             an app for testing the framework and the kit
  examples/                small apps with invented content, shown on the site: storefront · workshop · seating
  tests/                   the browser and release suites
  scripts/
    measures/              scripts that print sizes, speeds and memory
    tools/                 cut-font.py · draw-brand.py · stamp.py
  xtask/                   workspace tasks, including prebuilding the runtime and kit scripts
```

## Commands

From the repo root:

- `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace`, `cargo deny check`
- `cargo run -p site -- check` reads every view, and `cargo run -p site -- dev` serves the site on port 4400
- `npm run format:check`, `npm run lint`, `npm run types`, `cargo xtask prebuild --check` and `cargo xtask sizes`
- `actionlint`
- `ruff format --check` and `ruff check`, from `.venv/bin`
- The browser suites are in `tests/`. `docs/development.md` says which one each change needs.

## Conventions

- Comments and tests follow `docs/comments.md` — zero comments is the target, and a test holds behaviour, never a decision; sweep before committing.
- Prose follows `docs/writing.md`, from docs to commit bodies and replies: plain statements with the thing as their subject. Run the `prose-sweep` skill before committing, beside the comment sweep.
- One logical change per commit. Subject is `type:` plus an imperative that completes "If applied, this change will …", the act in its plain verb with its reason in the body — rubric: the `pull-request` skill.
- The framework names nothing in the kit, the blocks or an example.
- Example content is invented. Use no real company, product or person.
- Before adding complexity for a speculative or vanishingly unlikely race or security edge case, explain the concrete failure mode, likelihood, and complexity cost to the user and get their buy-in. Do not silently expand scope for theoretical robustness.
