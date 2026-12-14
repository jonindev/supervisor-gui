# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

Desktop app (Tauri 2) to manage a remote **supervisord** over SSH, agentless. UI text and README are in Spanish.

## Commands
```bash
pnpm install
pnpm tauri dev          # run the app (use this, NOT `pnpm dev`: in a plain browser the Tauri bridge is missing and api.ts rejects every call)
pnpm tauri build        # installer for current OS
pnpm check              # svelte-check (the only frontend lint/type check)
cargo test -p sv-core      # core tests (only parse.rs has unit tests)
cargo test -p sv-core parse::tests::<name>   # single test
```
Smoke test against a real server (no GUI; creates/deletes temp workers `sleeper`/`napper`):
`SV_HOST=… SV_PORT=22 SV_USER=… SV_PASS=… cargo run -p sv-core --example smoke`. Other examples: `configs_check`, `sudo_check`.

Linux build needs `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf`. Releases are built by `.github/workflows/release.yml` on tags `vX.Y.Z`.

## Architecture
Cargo workspace (`crates/sv-core`, `src-tauri`) + Svelte 5/Vite frontend at the root (no UI/chart libs; SVG charts are hand-written).

- **`crates/sv-core`** – all remote logic, no Tauri dependency.
  - `ssh.rs`: `Session` over `russh` (one persistent connection), auth (agent/password/key file), `known_hosts` verification, sudo modes (`none` / `sudo -n` / `sudo -S`), `~/.ssh/config` host listing.
  - `supervisor.rs`: `Supervisor` wraps a `Session` + `SupervisorConfig` (ctl path, conf dir, ext, service). `snapshot()` fetches everything (`/proc`, `supervisorctl status`, …) in a **single** remote command per refresh; per-worker CPU is computed from `/proc/<pid>/stat` deltas across snapshots, summing child processes. Config-mutating ops (`save_config`, `create_worker`, `rename_worker`, `delete_worker`) all go through `apply(rollback)`: `reread`+`update`, and on failure run the rollback command to restore the previous `.conf` (delete leaves a `.bak`).
  - `parse.rs`: parsers for `supervisorctl` / `/proc` output (the tested part). `error.rs`: `Error` serialized to the frontend as `{kind, message, …}` (e.g. host-key fingerprint prompts).
- **`src-tauri/src/lib.rs`** – thin layer: `AppState { RwLock<Option<Arc<Supervisor>>> }` and one `#[tauri::command]` per operation, all registered in `generate_handler!`. Adding a feature = method in `sv-core` → command here (+ register it) → wrapper in `src/lib/api.ts`. Structs cross the boundary as camelCase (`serde(rename_all)`), so TS types in `api.ts` must be kept in sync by hand.
- **Frontend** – `src/lib/api.ts` (typed `invoke` wrappers + types), `src/lib/store.svelte.ts` (global Svelte 5 runes store: connection, snapshot polling, toasts, output modal), `src/components/*`. Refresh/log polling pauses when the window is hidden; logs use polling of `supervisorctl tail` (no streaming).

## Gotchas
- `crates/sv-core` contains its own nested `.git` (the parent directory is not a git repo).
- CSP in `tauri.conf.json` only allows `ipc:` for connections; don't add network calls from the frontend.
- Credentials are never persisted nor kept in the frontend store (`store.connect` strips them; `reconnect()` re-prompts via `store.prefill` when secrets were needed). Backend zeroizes them (`ConnectParams::scrub`, `Zeroizing` sudo password). Keep it that way when touching auth code. Only profiles (no secrets) are saved via `load_profiles`/`save_profiles`.
- Target servers are assumed Linux; no `ProxyJump` support.
