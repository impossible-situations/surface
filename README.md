# Surface

Surface is a page framework for Rust services: it checks HTML views against typed data when an app is built, and draws them on the server.

- `surface` is the library an axum server calls. It holds the server's side, the build, the checker and the browser runtime.
- `surface-view` is the view language, and `surface-derive` describes a model to it.
- `surface-kit` is a set of components and page frames, kept as source to use or to copy.
- `surface-changes` tells every copy of an app what has changed, in memory, through Postgres, or through Valkey.
- `cargo-surface` starts, runs, checks and builds an app, and writes the skills a coding agent follows.

Surface is a prototype, and no product runs on it.

## Why it exists

Surface lets a Rust service draw its own pages, finds what does not match in them before they are served, and sends the browser a script only for the parts that need one.

## Goals

- A view that names data, a component, a class or an icon that does not exist fails the check, which names the file, the line and a fix.
- A page can be read, and its links and forms used, before any script arrives or with none at all.
- A menu, a dialog or a fold uses the browser's own element wherever one does the job.
- A control's script loads when someone first reaches for it, and what they pressed before it arrived is replayed.
- A build fails when a file grows past the size its app allows.
- An open page keeps working when a new release replaces the server behind it, and keeps what was half typed.
- The framework names no component, so an app can use the kit, change it or leave it out.
- A deployed app holds no checker, and building one needs Node only if the app writes its own scripts.

## What it can do

- An author writes a page as HTML with a Rust struct for its data, and the open page updates when a file is saved.
- A person saves a form and sees only what changed, with each refusal beside its field.
- A form redraws as it is answered, so fields can depend on answers and totals can be worked out by the server.
- A person sees the expected result of a change before the server answers, and the real one replaces it.
- An open page follows changes that other people make, and the server draws again only the parts that read what changed.
- A page shows at once and fills in its slow parts as they arrive.
- A person sends files with their progress shown, and signs on the screen.
- Dates print in each reader's time zone, and dates, numbers and money are written as English writes them.
- The same views draw email, markdown for agents, and pages for programs in other languages.
- An app takes a theme as data, held to the same rules as its own views.
- A component from the kit can be used as it is, given an app's own look with tokens, or copied into the app and changed.
- Several apps can be served as one program, each with its own styles, scripts and releases.

## Non-goals

- Routes, state, sign-in, permissions and the database are an app's own decisions: Surface is called by an axum server and does not replace it.
- Apps that draw in the browser or work offline are out of scope: every page is drawn on the server.
- Browsers from before 2024 are out of scope: styles are built for that year's releases and later.
- A general template language is out of scope: a view holds markup and simple expressions, and the work belongs in Rust.

## Start an app

```sh
cargo install --git https://github.com/impossible-situations/surface cargo-surface
cargo surface new shelf
cd shelf
cargo surface dev
```

You need Rust 1.97 or later. The new app has two pages, two forms and an `AGENTS.md` for coding agents. In a project you already have, `cargo surface skill` writes the same guide to `.claude/skills/`, with a second one on choosing, changing and writing components.

To see every component and an example app, run `npm ci` and then `cargo run -p site -- dev` in a checkout, and open <http://127.0.0.1:4400>.

## Guides

| Guide | Covers |
| --- | --- |
| [Components](docs/components.md) | The kit, choosing a control, and dialogs and menus |
| [Forms](docs/forms.md) | Drafts, files, and changes shown before their answer |
| [Reads and live pages](docs/data.md) | What is read, what is kept and which open pages are told |
| [Pages](docs/pages.md) | Slow parts, long lists, shared pages, letters and themes |
| [Builds and running](docs/releases.md) | What loads when, budgets, settings, stopping and proxies |
| [Wire format](docs/wire.md) | What a page and its server say to each other |
| [Development](docs/development.md) | Working on Surface itself, its suites and its images |

## Licence

Surface is under the [MIT licence](LICENSE). The Allo typeface is under the [SIL Open Font License](crates/surface-kit/kit/theme/allo-OFL.txt), and the icons are from [Lucide](crates/surface-kit/kit/theme/lucide-LICENSE.txt), under the ISC licence.
