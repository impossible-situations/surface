# Builds and running

What a build makes, what loads when, and how an app runs.

## What loads when

| Loads | What |
| --- | --- |
| With every page | `core.js`: the loader, with the modules listed under `always` in `surface.json` |
| When a pointer or focus reaches it | The island there, in one file with the behaviours it composes |
| When a pointer or focus reaches a link or form | `patch` |
| When a pointer rests on a link | The page behind it, which the click then uses |
| When a pointer or focus reaches a menu's or a dialog's trigger with a `from` address | `later`, which fetches what it opens |
| When a pointer or focus reaches a form with `filter` | `filter` |
| When an element enters the viewport | An island with `data-load="visible"`, watched by `IntersectionObserver` |
| When the page is idle, on a touch screen | Every island on the page and `patch`, because a finger gives no notice before it lands |
| When the page is idle | `live` and the page's own script on a page with a live view, and `unsaved`, `draft`, `refresh`, `stream`, `follow` and `fill` when the page has the feature |
| When a pointer or focus reaches a form with `guess` | `guess` |
| When a form with files is sent | `upload` |
| When a new release replaces a page with something typed in it | `keep` |
| With the first menu, or a control that has a `from` address | `overlay` |

A module belongs under `always` only if a page needs it before anyone touches the page, or if the first touch would be lost without it.

An island is named in the markup by its address, so a page lists the scripts that are on it and the modules they share, however many the app has. For every island with `data-load="idle"`, the server emits `<link rel="modulepreload">` after the importmap in `<head>`, so the browser fetches the script immediately and mounts it when idle.

A page for the public often needs less than the rest of the app. List it under `kinds` in `surface.json`, with what it always loads, and give its `Document` that `kind`. A link between pages of different kinds loads the next one in full.

```json
"modules": { "always": ["links", "forms", "commands"], "wanted": ["patch"], "kinds": { "shop": [] } }
```

## What a page may weigh

`budgets` in `surface.json` limits each file, compressed, and `build` fails when one is over. `"view_css"` limits what a single view adds to `app.css`, which every page downloads. `build` lists the largest.

The icon file holds only the icons a view uses. An icon chosen by data is a value of an enum, so the build knows which there can be:

    surface::view::names! { pub enum Icon { Box = "box", Building2 = "building-2" } }

## Typefaces

A whole typeface can weigh more than the rest of a page. `scripts/tools/cut-font.py` keeps the weights and letters that are used, and prints a `faces.css` for them:

```bash
uv run --with fonttools --with brotli scripts/tools/cut-font.py AlloVariable.ttf allo app/theme wght=400:600 opsz=14 ROND=50
```

`allo.woff2` holds what a page in English needs. `allo-more.woff2` holds other Latin letters and symbols, and a browser fetches it only for a page that shows one. Text is drawn in Arial until the face arrives, set to the same size and line height so that little moves.

## Addresses and formats

A page, its changes and its markdown each have an address, so no cache can hand one out as another.

| Address | Answers with |
| --- | --- |
| `/shop/mug` | The page |
| `/shop/mug?_format=patch` | What changes in a page that is already open |
| `/shop/mug?_format=md` | Markdown |

The server takes `_format` out before the app sees the address, so an app cannot repeat it in a link. It keeps `_format` on a local redirect. When a `GET` or `HEAD` request for `?_format=patch` carries a `Sec-Fetch-Dest` header of `document`, `iframe`, `frame`, `embed`, `object` or `fencedframe`, the server redirects it to the page address. When a request only sends `Accept: text/markdown`, the server redirects it to the markdown address. `ask.markdown(...)` sends a private response by default, and `ask.markdown_shared(...)` sends a public, cached response.

## Where it runs

An app is one program and its `build/` folder. The framework is a library that an axum server calls, so the server, its state, its sign-in and its other addresses stay the app's. An app hands over what it is made of:

```rust
pub fn app() -> App {
  App::new(env!("CARGO_MANIFEST_DIR"), 4400, models::views(), serve::routes)
    .library(KIT)
    .changes(changes)
    .outside(sessions())
    .alone(Router::new().route("/", get(|| async { Redirect::to("/jobs") })))
}
```

`surface::run(app())` runs it by itself. `Sites` runs several as one program, as `apps/site/src/main.rs` does:

```rust
Sites::new(env!("CARGO_MANIFEST_DIR")).add("home", home::app()).add("workshop", workshop::app()).chrome(bar::frame).run(4400);
```

- Each keeps its own routes, styles, scripts, budgets and releases, and owns whole addresses. Two may not own the same one.
- `alone` holds what an app answers only when it has the host to itself.
- `chrome` puts markup around every page of every site. The sites cannot see it.

A program that has more to it puts the same pieces together itself:

```rust
let settings = Settings::new(env!("CARGO_MANIFEST_DIR")).hosts(hosts).store(bucket).changes(changes).outline_key(secret);
let Some(surface) = surface::start(settings, models::views()).await else { return Ok(()) };
let pages = surface.around(pages().with_state(state));
let app = Router::new().merge(pages).merge(session()).merge(surface.health());
surface::serve(&surface, surface::listen(4400).await?, app).await?;
```

| Piece | Does |
| --- | --- |
| `surface::start` | Runs the command the program was given. `serve` and `dev` hand back a surface to serve, and every other command is done when it returns `None` |
| `surface.around(pages)` | Adds this release's files, older ones from the store, and live pages. Gives handlers their `Ask`, reads `_format`, sets the security headers, compresses, and refuses a POST from anywhere but this site's own pages |
| `surface.health()` | Adds `/healthz/alive`, and `/healthz/ready`, which answers 503 once the program has been asked to stop. Both give the version of Surface the program was built with |
| `surface::serve` | Serves until SIGTERM or Ctrl-C, then stops as [Stopping](#stopping) says |
| `surface::listen` | Listens on `HOST` and `PORT`. An app can bind its own listener instead |

- An address goes outside `around` when something else posts to it, such as a webhook, a JSON API or a browser acting by itself. It then has to know its caller some other way, and gets none of those headers.
- `views!` lists each model with its view, so a handler calls `ask.draw(&MembersPage { … })` and a model without a view does not compile. A model with two views is named each time, with `ask.view("ship-live", &model)`.
- An error's `into_response` calls `surface::defer(|ask| …)` to become a page, a patch or a sign-in, whichever was asked for. Handlers then use `?`.
- `store` says where the files of older releases are kept. Left out, they are in `store/` inside `SURFACE_BUILD` (`build/store/` by default).

`build` writes the compiled views to `build/views.json`. A program built with `--no-default-features` serves and publishes them, and holds no checker, build or dev loop. It refuses a build whose data has other types than its own. Themes held as data need the checker, so an app that takes them keeps the `tools` feature.

| Setting | Does |
| --- | --- |
| `HOST`, `PORT` | The address to listen on. Without `HOST` only this machine can reach it |
| `PUBLIC_HOST` | The names people reach it by over HTTPS, with commas between them. Outside dev mode, the server sends `Strict-Transport-Security: max-age=63072000; includeSubDomains; preload` for any matching host, instructing browsers to require HTTPS on every subdomain for two years |
| `OPEN` | `1` opens the app in a browser once it listens. `cargo surface dev` sets it on a Mac, and `0` stops that |
| `SURFACE_PROVE` | Checks every part against one made from nothing. It is not in a program built without `tools` |
| `SURFACE_SOURCE` | The folder that holds `surface.json` and the views, if it is not the app's own |
| `SURFACE_BUILD` | The folder to serve, if it is not `build/` in the app's own |
| `SURFACE_STORE` | The folder for the files of older releases, defaulting to `store/` inside `SURFACE_BUILD` |
| `SURFACE_CLOSE_MS`, `SURFACE_DRAIN_MS` | How long each step of [stopping](#stopping) takes, in milliseconds: 5,000 and 20,000 if not set |

Run `publish` once for each release, before any copy of it starts. It keeps trying for a few seconds when the store does not answer. If every copy ran it, none could start or go back to an older release while the store was down.

## Stopping

A program that is asked to stop leaves in three steps, so a balancer can move people to another copy first:

1. `/healthz/ready` answers 503, and every other address still works. Each answer closes its connection.
2. After `SURFACE_CLOSE_MS`, it takes no more connections and ends the streams. Their pages connect again, to another copy.
3. What is under way has `SURFACE_DRAIN_MS` to finish. The program then exits, and says so if something was cut off.

Give the first step longer than the balancer takes to notice, and let the platform wait longer than both together before it kills the program. `/healthz/alive` answers 200 throughout, so a stopping program is not restarted. The dev server skips the first step.

## A session cookie

Name it `__Host-session` and set it with `Path=/; Secure; HttpOnly; SameSite=Lax`. A browser accepts that name only from a secure address, for that host alone. `ask.is_secure()` says whether the reader's address is one, so an app can use a plain name on a developer's machine. Give someone a new id when they sign in, and forget the old one. `examples/storefront/src/sessions.rs` does this, and keeps the bag they filled before.

## When a session ends

Answer a patch with `ask.answer().open("signed-out").signed_out().send()`, and a page with a redirect to sign in. A link or a page someone goes to is then loaded in full, which reaches the redirect. A form, a menu or a draft opens the dialog and leaves the page as it is, with everything that was typed. `<SignedOut href="/login">` is that dialog.

## Behind a proxy

- The server compresses dynamic responses above 256 bytes (excluding images, fonts and event streams) at level 4 with brotli or gzip according to `Accept-Encoding`, refusals and errors included. The build precompresses static assets with brotli quality 11. Event streams use light gzip, because each reader's stream holds its own compressor.
- ETags are weak, so they survive a proxy that compresses again.
- Turn off proxy features that rewrite HTML or add a script. The content security policy blocks what they add.
- A proxy that caches a shared page answers `Accept: text/markdown` with the page it kept. To avoid that, have it add `_format=md` to the query when the header asks for markdown.
- Clear shared pages from the proxy's cache when a release goes out.
- A stream sends something at least every 20 seconds and ends after about ten minutes, when the browser opens another. The proxy must not hold it back or cut it off sooner.
