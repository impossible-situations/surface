# Development

How to set up, what to run after each kind of change, and how a release is made.

## Setting up

```sh
npm ci
python3 -m venv .venv && .venv/bin/pip install --group dev
cargo build --workspace
```

The suites use the Chrome that is installed. `BROWSER=webkit` and `BROWSER=firefox` choose another engine.

## Rules

- The framework names nothing in the kit, the blocks or an example. `tests/portable.py` checks this.
- `cargo run -p site -- check` reads every view here. Run it after changing a view, a style or a token.
- After changing the runtime or a script in the kit, run `cargo xtask prebuild` and commit `built.json`.
- Raise the number for the shape of a build whenever a program could misread a `views.json` made before the change.
- Keep the text in a field at 16px or more on a touch screen, because Safari on iPhone zooms the page when a smaller one takes focus.
- Example content is invented. Use no real company, product or person.
- Comments and tests follow [comments.md](comments.md), and prose follows [writing.md](writing.md).
- A release of a dependency is taken once it is two days old. `.cargo/config.toml` holds this, so `cargo update` passes over newer ones.
- `deny.toml` lists the crates that may not come in, each with its reason, and the licences that may.

## Suites

Each is a script that takes about a minute or less. `tests/harness.py` compiles the app under test, builds it in a temporary folder and serves it on a free port, so suites can run side by side. `tests/engine.py` holds what differs between browsers.

`tests/browser.py`, `tests/kit.py`, `tests/pressure.py`, `tests/reads.py` and `tests/site.py` have sections that run at the same time, half as many as there are processors. `MANY=3` sets another number, and naming sections runs only those:

```sh
.venv/bin/python tests/browser.py drafts overlays
```

| After changing | Run |
| --- | --- |
| Any Rust | `cargo fmt --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test --workspace` and `cargo clippy -p workshop --no-default-features -- -D warnings` |
| `Cargo.toml` or `Cargo.lock` | `cargo deny check` |
| `.github/` | `actionlint` |
| `serve.rs` or `release.rs` | `tests/release.py` |
| Any Python | `ruff format --check` and `ruff check` |
| Any TypeScript | `npm run format:check`, `npm run lint`, `npm run types` and `cargo xtask prebuild --check` |
| `runtime/core/`, `feed.rs`, `stream.rs` or `http/` | `tests/pressure.py` |
| `held.rs`, `patch.ts`, `patch/` or `draft.ts` | `tests/answers.py` |
| `changes.rs`, `reads.rs`, `shelf.rs`, `show.rs`, `live.rs`, `follow.ts` or `surface-changes` | `tests/reads.py` and `cargo test -p surface-changes --all-features`, with Postgres and Valkey to use. A line that says `STALE` is a page that was wrong |
| `behaviours/` or `kit/components/` | `tests/kit.py` in all three engines, and `cargo xtask sizes` |
| `blocks/` or `runtime/` | `cargo xtask sizes` |
| `upload.rs`, `upload.ts` or the signature | `tests/uploads.py` |
| `cargo-surface`, the starter or `apps/site/start.json` | `tests/portable.py` and `tests/start.py` |
| `apps/site/` | `tests/site.py`, `tests/layout.py site` and `scripts/measures/weight.py --check` |
| A component's guide or example | `cargo test -p surface-kit` and `tests/site.py` |
| An example | Its own `checks.py` |
| Anything that listens, observes or keeps a list in the browser | `tests/leaks.py` in Chrome |

Before a change is done, run `tests/browser.py`, `tests/release.py`, `tests/dev.py` and `tests/layout.py`.

`tests/reads.py` needs Postgres, and `cargo test -p surface-changes --all-features` tests Postgres and Valkey when `SURFACE_TEST_POSTGRES` and `SURFACE_TEST_VALKEY` are set:

```sh
docker run -d --rm --name surface-try-pg -e POSTGRES_HOST_AUTH_METHOD=trust -p 127.0.0.1:55432:5432 postgres:17-alpine
docker run -d --rm --name surface-try-valkey -p 127.0.0.1:56379:6379 valkey/valkey:8-alpine
SURFACE_TEST_POSTGRES=postgres://postgres:surface@127.0.0.1:55432/postgres \
  SURFACE_TEST_VALKEY=valkey://127.0.0.1:56379 \
  cargo test -p surface-changes --all-features
```

## Measures

The scripts in `scripts/measures/` print figures. `drawing.py` and `serving.py` use release builds, and naming parts of one runs only those.

| Script | What it measures |
| --- | --- |
| `scripts/measures/drawing.py` | How long a browser takes to show a change, on a fast and a slow processor and over a network |
| `scripts/measures/serving.py` | How many requests, open pages and uploads one server carries, and the memory it uses |
| `scripts/measures/weight.py` | What each section of the site sends. It writes `apps/site/measures.json`, which the measures page shows |
| `scripts/measures/cost.py` | The processor time, memory, build time and program size of everyday requests |

Four checks fail when something grows:

| Check | What it holds |
| --- | --- |
| `cargo xtask sizes` | Each kit component, block and runtime module stays inside its step in `crates/surface-kit/sizes.json`, compressed. A new one has to be given a step. Move one up a step only when what it gained is worth the bytes |
| `scripts/measures/cost.py --against <checkout>` | This checkout costs no more than another one |
| `scripts/measures/weight.py --check` | The measures page is within 5% of what the site sends |
| `tests/leaks.py` | Elements, listeners and memory stay level while someone moves between pages, uses live views and menus, and follows streams |

`cost.py` counts processor time, so other work on the machine changes it little. It takes the lowest of several rounds and measures again before it fails.

The `Cost` workflow runs it when a pull request is ready for review, and compares it with the branch it merges into. It also runs on `main` whenever someone starts it, and every day that `main` has changed. A day with no change repeats the last result and builds nothing. There it compares with the last commit on `main` that passed, so a rise keeps failing until it is fixed or accepted. To accept one, start the workflow with `against` set to the commit that brought it. The table is in the run's summary.

## An example

An example is a crate in `examples/` with its own `checks.py`. To put it on the site, add it to `apps/site/src/main.rs`, write a file for it in `apps/site/tour/` and name that file in `apps/site/src/tour.rs`. The example does not know about the site.

## Images

The `Dockerfile` makes two images, each a static program and its build on an empty base:

```sh
docker build --target site -t surface-site .
docker build --target workshop -t surface-workshop .
docker run --rm --read-only -p 8080:8080 surface-workshop
```

- `workshop` is built without the checker, as a deployed app is. `site` keeps it, because the editor on its kit pages checks what is typed.
- Both allocate with mimalloc. The programs use it only when built for musl, whose own allocator slows down when many threads use it at once. The `CFLAGS` in the `Dockerfile` turn off huge pages, which mimalloc's own CMake build does by default and its Rust crate does not.
- Views, styles and scripts are built inside the image, from the same commit as the program.
- A manual `docker build` uses `version = "0.0.0"` unless `scripts/tools/stamp.py` runs first.

## Versions

A version is `YY.WWD.S`: the ISO week-year, the ISO week times ten plus the day of the week, and the seconds since midnight UTC. `26.527.60000` was committed on Sunday of week 52 in 2026. None of the three has leading zeros, so it is a version Cargo accepts.

`scripts/tools/stamp.py` works it out from the time of the last commit, so building a commit again gives the same version. It writes the version into `Cargo.toml` and `Cargo.lock`, which every crate here takes it from, and prints it. In the repository both say `0.0.0`, and a stamped copy is not committed to `main`.

CI stamps the checkout it builds images from. The version is the image's tag and label, and a running program gives it at `/healthz/alive`.

## A release

1. Wait for the checks of the last commit on `main` to pass.
2. Run the `Release` workflow. It stamps the crates, commits that beside `main` and pushes the tag `v<version>`.

`cargo surface new` gives an app the release its own command came from. A command installed from `main` gives it `main`.
