# Development

How to set up, what to run after each kind of change, and how a release is made.

## Setting up

```sh
npm ci
python3 -m venv .venv && .venv/bin/pip install -r tests/requirements.txt
cargo build --workspace
```

The suites use the Chrome that is installed. `BROWSER=webkit` and `BROWSER=firefox` choose another engine.

## Rules

- The framework names nothing in the kit, the blocks or an example. `tests/portable.py` checks this.
- `cargo run -p site -- check` reads every view here. Run it after changing a view, a style or a token.
- After changing the runtime or a script in the kit, run `cargo run -p prebuild` and commit `built.json`.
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
| Any TypeScript | `npm run types` and `cargo run -p prebuild -- --check` |
| `runtime/core/`, `feed.rs`, `stream.rs` or `http/` | `tests/pressure.py` |
| `held.rs`, `patch.ts`, `patch/` or `draft.ts` | `tests/answers.py` |
| `changes.rs`, `reads.rs`, `shelf.rs`, `show.rs`, `live.rs`, `follow.ts` or `surface-postgres` | `tests/reads.py`, with a Postgres to use. A line that says `STALE` is a page that was wrong |
| `behaviours/` or `kit/components/` | `tests/kit.py` in all three engines |
| `upload.rs`, `upload.ts` or the signature | `tests/uploads.py` |
| `cargo-surface`, the starter or `site/start.json` | `tests/portable.py` and `tests/start.py` |
| `site/` | `tests/site.py` and `tests/layout.py site` |
| A component's guide or example | `cargo test -p surface-kit` and `tests/site.py` |
| An example | Its own `checks.py` |

Before a change is done, run `tests/browser.py`, `tests/release.py`, `tests/dev.py` and `tests/layout.py`.

`tests/reads.py` needs a database to use:

```sh
docker run -d --rm --name surface-try-pg -e POSTGRES_HOST_AUTH_METHOD=trust -p 127.0.0.1:55432:5432 postgres:17-alpine
```

## Measures

The scripts in `measures/` print figures and pass no judgement. They use release builds and Chrome. Naming parts of one runs only those.

| Script | What it measures |
| --- | --- |
| `measures/drawing.py` | How long a browser takes to show a change, on a fast and a slow processor and over a network |
| `measures/serving.py` | How many requests, open pages and uploads one server carries, and the memory it uses |
| `measures/weight.py` | What each section of the site sends. It writes `site/measures.json`, which the measures page shows |

## An example

An example is a crate in `examples/` with its own `checks.py`. To put it on the site, add it to `site/src/main.rs`, write a file for it in `site/tour/` and name that file in `site/src/tour.rs`. The example does not know about the site.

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

## A release

1. Set `version` in `Cargo.toml`.
2. Run the suites in all three engines.
3. Tag the commit `v<version>`. `cargo surface new` gives new apps that tag, so an app cannot be made from a version with no tag.
