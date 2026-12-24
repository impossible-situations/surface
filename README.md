# Surface

A page framework for Rust services. Views are HTML files that the build checks against typed data, and the server draws them. The browser gets HTML, one stylesheet and a runtime of 1.9 kB. Most other scripts load when someone first uses the part that needs them.

Surface is a prototype. No product runs on it.

## Start an app

```sh
cargo install --git https://github.com/impossible-situations/surface cargo-surface
cargo surface new shelf
cd shelf
cargo surface dev
```

You need Rust 1.97 or later. The new app has two pages, two forms and an `AGENTS.md` for coding agents. In a project you already have, `cargo surface skill` writes the same guide to `.claude/skills/`, with a second one on choosing, changing and writing components.

To use a checkout of this repository in place of a release, run `cargo run -p cargo-surface -- new shelf --path .` here.

## The site

```sh
cargo run -p site -- dev
```

It opens on <http://127.0.0.1:4400> with the overview, the getting started page, the measures, the workshop example and the two test apps.

## Guides

| Guide | Covers |
| --- | --- |
| [Components](docs/components.md) | The kit, choosing a control, and dialogs and menus |
| [Forms](docs/forms.md) | Drafts, files, and changes shown before their answer |
| [Reads and live pages](docs/data.md) | What is read, what is kept and which open pages are told |
| [Pages](docs/pages.md) | Slow parts, long lists, shared pages, letters and themes |
| [Builds and running](docs/releases.md) | What loads when, budgets, settings and proxies |
| [Wire format](docs/wire.md) | What a page and its server say to each other |

## Folders

| Path | Holds |
| --- | --- |
| `crates/surface/` | The server, the build, the checker's commands and the browser runtime |
| `crates/surface-view/`, `crates/surface-derive/` | The view language and `#[derive(Model)]` |
| `crates/surface-kit/` | Components in `kit/`, and larger arrangements of them in `blocks/` |
| `crates/surface-postgres/` | Tells every copy of an app what has changed, through Postgres |
| `crates/cargo-surface/` | `cargo surface`, the starter app and the agent skill |
| `crates/prebuild/` | Compiles the runtime and the kit's scripts, so that an app needs no Node |
| `examples/` | Apps with invented content |
| `site/` | The public site, and the bar over every example |
| `tests/` | The suites, and two apps made to be tested |

[CONTRIBUTING.md](CONTRIBUTING.md) says how to work here and which suite covers what.

## Licences

Surface is under the [MIT licence](LICENSE). The Allo typeface is under the [SIL Open Font License](crates/surface-kit/kit/theme/allo-OFL.txt), and the icons are from [Lucide](crates/surface-kit/kit/theme/lucide-LICENSE.txt).
