# Pages

Slow parts, long lists, shared pages, light and dark, stylesheets, letters and themes.

## Slow parts

`<Late id="totals" from="/ledger/totals" label="Totals">` holds the place of something that takes longer than the rest of the page. The page arrives without waiting for it. If it fails, it says so and offers another try. Put the shape of what is coming inside it, so nothing moves when it arrives.

The address in `from` has to be whole. A value printed inside an address is encoded as one piece of it, so `from="/totals{query}"` does not work and `from="{totals}"` does.

## Long lists

`<More for="entries" key="{last}" href="…" from="…" />` after a list loads the next rows a screen before they are reached.

- `from` answers with the new rows, put at the end of the list, and with the next `<More>`.
- `href` is the page with those rows on it. It becomes the page's address, so going back or loading again brings the same list. With no script it is a plain link.
- `content-visibility: auto` on a row leaves it undrawn while it is off the screen. It does nothing for a table's rows.
- Stop somewhere, such as at 2,000 rows, and go on as a new page.

## Personal parts of a shared page

A page drawn with `shared: true` is the same for everyone and can be cached. `from="/yours"` on an element fills it for whoever is looking, once the page is open. Until then it shows what it holds, so give it the same height.

For markdown answers, `ask.markdown` sends a private response (`Cache-Control: private, no-cache`, `Vary: accept, cookie`) and `ask.markdown_shared` sends a public, cached response (`Cache-Control: public, max-age=60`, `Vary: accept`).

## Light and dark

The kit's colours follow the device. `data-scheme="light"` or `"dark"` on `<html>` overrides that. To keep someone's choice, put it in a cookie and list the cookie in `surface.json`:

```json
"remembers": { "scheme": ["light", "dark"] }
```

Every page then has `data-scheme` before it is painted, if the cookie holds one of those values. A page drawn with `shared: true` is the same for everyone, so a small script in its head reads the cookie. Any other page has the attribute from the server.

To change the choice, set the cookie and the attribute, or remove both to follow the device. `apps/site/bar/app/dock/scheme-pick.ts` does this. A form whose handler sets the cookie and redirects also works on pages that are not shared, with no script.

Add `("color-scheme", "light dark")` to a `Document`'s `meta`, so the empty page is the right colour while its styles load.

## Pages inside a page

An `<iframe>` can show another page of the same site, such as a preview. Draw the outer page with `Document { allow_frames: true, .. }` and the inner page with `allow_embedding: true`. Outside dev mode, the server sends `X-Frame-Options: DENY` and `frame-ancestors 'none'` in `Content-Security-Policy` by default; `allow_embedding: true` changes them to `SAMEORIGIN` and `'self'` and leaves out `Sites::chrome` on the inner page. No other site can frame either page.

## Stylesheets

### Single app

A build writes one `app.css` containing only the component stylesheets and utilities the app's views use, in six layers: `@layer reset, tokens, base, brand, component, utility`. `view_css` under `budgets` in `surface.json` caps the compressed bytes a single view adds to `app.css` that no other view uses. Keeping one shared sheet compresses tighter with Brotli and lets `patch.ts` swap regions without extra stylesheet requests or flashes of unstyled content.

### Sites with shared chrome

A `Sites` binary mounts several apps together and can wrap their pages with `Sites::chrome`. Give the chrome app its own stylesheet with prefixed tokens and resets on its own classes, and leave `@kit` out of its `sources` so it does not emit another `reset.css`, `tokens.css` or `base.css`. `Sites::chrome` puts a `<link>` to that cached stylesheet in each mounted page's head without overwriting the site's tokens or base styles.

### CMS and untrusted themes

`Theme::read` and `Theme::over` build a standalone stylesheet in `Theme.css`, placing `tokens.json` in `@layer brand` between `base` and `component`. Serve that sheet at a route, pass its URL to `Document.sheet`, and list its path prefix under `styles` in `surface.json` so the page's content security policy allows it. For a tenant with multiple templates, `Theme::pages` and `ThemePages::over` compile all of them together and bundle one stylesheet (`ThemePages::css()`) shared across every page. `Theme::markup` checks and compiles a template without bundling CSS, for previews that reuse the host page's stylesheet. When an editor previews untrusted theme CSS, render the preview inside an `<iframe>` whose document sets `allow_embedding: true` (with `allow_frames: true` on the editor page) so the theme's styles stay isolated from the editor.

## Layout

`/dev/layout` on the dev server shows each page listed under `layout` in `surface.json` at each width. It opens every menu and dialog, and lists a control that is covered, cut off, outside the page or too small to press beside another. `?page=/services` looks at one page. While you work, the same faults for the open page are in the browser's console.

## Letters

A view marked as a letter in `views!` is drawn for email: `surface.letter("Your order", &model, &reader, site)` answers with its HTML and its text. The same components and tokens work, with its styles inside it and each token as a plain colour or length. `check` refuses what a mail client would drop, such as a form, an island or an icon.

## Drawing for another language

A program in Node, Python or anything else can keep `draw` running, write a line of JSON to it and read a line back:

    {"view": "receipt", "data": {…}, "language": "en-AU", "zone": "Australia/Sydney"}
    {"html": "…"}

Data of the wrong shape answers with an `error` that names the field.

## Themes

A theme is a folder of views, styles and tokens that no build of the app has seen. It is held to the same rules as the app before it is used, and to a limit on how much work a page may do.

- `theme.json` says which version of the view language it is written in. A program refuses one that is newer than it reads.
- `schema.json` says what a page is given. `plant.schema.json` does so for the page `plant` alone.
- `tokens.json` sets the kit's tokens. A theme names its own `brand-…`.
- A theme's files (names and contents together) cannot exceed 256 KiB.
- A theme cannot bring a script (`.ts`, `.js`, `.mjs`, `.cjs`, `.mts` or `.cts`).
- A theme cannot bring layered stylesheets (`reset.css`, `tokens.css`, `base.css` or `faces.css`).
- A theme's stylesheets cannot fetch external resources: `@import`, `@font-face`, `url(`, `image-set(` and `src(` are refused, including comment-split and backslash- or hex-escaped forms.

`cargo surface theme themes/garden plant` checks how the theme in that folder draws the page `plant`. `cargo surface themes themes plant` checks every theme in a folder.
