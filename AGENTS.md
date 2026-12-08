# AGENTS.md

## Architecture

Pocket Manager is a single portable exe (`src-tauri`, Rust) that serves the React UI (`src`) on `127.0.0.1` and opens it in Edge. `src-tauri/bridge` is the small HTTP/WebSocket layer that replaced Tauri; `#[bridge::command]` functions are registered in `src-tauri/src/main.rs`. Everything the app writes goes in `data/` next to the exe.

Run locally: `npm run build && npm run serve`, then open the URL the exe prints.

## Validation

- `npm test` — vitest, using the standalone `vitest.config.ts` (default `node` environment; the app's vite plugins are intentionally **not** applied to tests)
- `cargo test` in `src-tauri` — Rust tests (clean-up scanner, custom sources, etc)
- `npx tsc` — typecheck; `tsconfig.json` includes `src`, so test files are typechecked too
- Do **not** use ESLint as a gate: the config is legacy-format (`eslintConfig` in `package.json`) under ESLint 9, so it fails out of the box (needs `ESLINT_USE_FLAT_CONFIG=false`), and the codebase has ~240 pre-existing problems. Don't try to fix linting as a side effect of other work.

## Testing pitfalls

- **Jotai vanilla stores cache atom reads** and only invalidate on atom dependencies — mutating a closure variable (e.g. `atom(() => current)` where `current` is reassigned) does *not* invalidate. Simulate refreshes with `store.set(sourceAtom, newValue)`.
- The app no longer uses Tauri. The UI talks to the exe through `src/host/*` (commands over `POST /api/invoke/<name>`, events over a WebSocket). In tests, answer commands with `mockInvoke` from `src/host/transport.ts`.
- Atoms with async reads (e.g. `atomWithAppLocalStorage`) make `store.get` return a promise — await it.

## Environment pitfalls

- If npm fails with `EPERM` on `~/.npm` (root-owned cache files): fix with `sudo chown -R <your-uid>:<your-gid> ~/.npm`, or run with `--cache <writable-dir>` (sandboxed agent terminals cannot write to `~/.npm` at all).
