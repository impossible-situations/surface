# Development

How to set up, what to run after each kind of change, and how a release is made on the Blood port.

## Setting up

```sh
npm ci
blood check
blood test
```

The browser suites and browser measures drive the installed Chrome binary directly over the Chrome DevTools Protocol (`surface-cdp`). No Python, virtualenv, or Playwright installation is required.

## Rules

- The framework (`blood/packages/surface*`) names nothing in `surface-kit`, `blocks`, or an example.
- Keep the text in a field at 16px or more on a touch screen, because Safari on iPhone zooms the page when a smaller one takes focus.
- Example content is invented. Use no real company, product or person.
- Comments and tests follow [comments.md](comments.md), and prose follows [writing.md](writing.md).

## Suites and Tools

All verification, benchmarking, and repository maintenance tools are compiled Blood binaries in `blood/packages/`:

| Binary | Covers |
| --- | --- |
| `blood check` & `blood test` | Type, capability, linearity, view compiler, CSS bundler, `h2c`, `surface-cdp`, and unit tests |
| `surface-test` | End-to-end HTTP headers, CSP/Trusted Types, CSRF, 1 GB upload early-reject, receipts, 4-worker `SO_REUSEPORT` `SIGTERM` drain, workbench/theme sandbox, CLI tools, and real headless Chrome CDP desktop/mobile layout & leak checks |
| `surface-bench` | 14 `cost` scenes, 1-core and N-core (`--workers N`) throughput bursts, `--stress`, Chrome CDP `--weight`, and Chrome CDP `--drawing` |
| `surface-cli` | `new`, `check`, `sizes`, `watch`, `stamp`, `draw-brand`, and `cut-font` |

## Images and Versions

`Dockerfile.blood` builds the Blood workshop app onto a minimal Linux runtime with `libbrotli1` and `tzdata`, running as non-root `65532:65532`.

A version is `YY.WWD.S`: the ISO week-year, the ISO week times ten plus the day of the week, and the seconds since midnight UTC. `surface-cli stamp` computes it from `HEAD` and writes it into `Cargo.toml` and `Cargo.lock` (use `--dry-run` to print without writing).
