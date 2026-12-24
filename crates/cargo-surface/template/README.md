# {{name}}

A reading list, to change into whatever you are making.

    cargo surface dev

It opens on <http://127.0.0.1:4400>, and `PORT=4500 cargo surface dev` moves it. Saving a view or a style updates the open page. Saving Rust compiles it first.

| Path | Holds |
| --- | --- |
| `src/main.rs` | The data, the addresses and what each one answers |
| `src/models.rs` | What each view is given |
| `app/pages/` | A view and its styles for each page |
| `app/theme/tokens.css` | Colours and sizes, set over the kit's |
| `surface.json` | Where views come from, and how dates and numbers print |
| `AGENTS.md` | How to work here, for a coding agent |
| `KIT.md` | How to choose, restyle, change and write components |

- `cargo surface check` reads every view and names the file, line and fix for anything wrong.
- `cargo surface parts` lists the components, and `styles` the classes.
- `cargo surface add dialog` copies a component of the kit into `app/ui/`, where it is yours to change.
- `cargo surface build` makes a release, and `cargo surface serve` runs it.

A script of your own, in a `.ts` file beside a view, needs esbuild: `npm install --save-dev esbuild`. Nothing else needs Node.
