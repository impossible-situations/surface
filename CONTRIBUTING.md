# Working here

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
- Example content is invented. Use no real company, product or person.
- Write a comment only for something the code cannot say, such as a rule of another system.

## Suites

Each is a script that takes about a minute or less, and they use different ports.

| After changing | Run |
| --- | --- |
| Any Rust | `cargo test --workspace` and `cargo check -p workshop --no-default-features` |
| Any TypeScript | `npm run types` and `cargo run -p prebuild -- --check` |
| `runtime/core/`, `feed.rs` or `http.rs` | `tests/pressure.py` |
| `held.rs`, `patch.ts` or `draft.ts` | `tests/answers.py` |
| `changes.rs`, `reads.rs`, `show.rs`, `live.rs`, `follow.ts` or `surface-postgres` | `tests/reads.py`, with a Postgres to use. A line that says `STALE` is a page that was wrong |
| `behaviours/` or `kit/components/` | `tests/kit.py` in all three engines |
| `upload.rs`, `upload.ts` or the signature | `tests/uploads.py` |
| `cargo-surface`, the starter or `site/start.json` | `tests/portable.py` and `tests/start.py` |
| `site/` | `tests/site.py` and `tests/layout.py site` |
| A component's guide or example | `cargo test -p surface-kit` and `tests/site.py` |
| An example | Its own `checks.py` |

Before a change is done, run `tests/browser.py`, `tests/release.py`, `tests/dev.py` and `tests/layout.py`.

`tests/reads.py` starts and stops nothing itself. Give it a database first:

```sh
docker run -d --rm --name surface-try-pg -e POSTGRES_HOST_AUTH_METHOD=trust -p 127.0.0.1:55432:5432 postgres:17-alpine
```

`tests/strain.py`, `tests/feel.py` and `tests/scale.py` measure and pass no judgement. `tests/weigh.py` writes the figures for the measures page.

## An example

An example is a crate in `examples/` with its own `checks.py`. To put it on the site, add it to `site/src/main.rs`, write a file for it in `site/tour/` and name that file in `site/src/tour.rs`. The example does not know about the site.

## A release

1. Set `version` in `Cargo.toml`.
2. Run the suites in all three engines.
3. Tag the commit `v<version>`. `cargo surface new` gives new apps that tag, so an app cannot be made from a version with no tag.
