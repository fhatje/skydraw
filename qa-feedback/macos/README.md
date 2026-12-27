# macOS QA & Verification Guide

This folder tracks manual and agent-assisted QA passes for **Pure-MCP Overmark on macOS** (Apple Silicon and Intel).

## Where to Write Feedback

- Write your structured QA report and critique to **`qa-feedback/macos/REPORT.md`**.
- Keep any local desktop screenshots strictly inside **`qa-feedback/macos/screenshots/`** (this directory is gitignored in `.gitignore` so private desktop captures are never committed to public GitHub).
- Never include usernames, hostnames, absolute home directory paths, API keys, tokens, or personal window contents in `REPORT.md`.

## macOS Test Checklist

### 1. Clean Build, CI Parity & Local Code Signing
- Verify prerequisites: Xcode Command Line Tools (`xcode-select --install`), Node.js 20+, Rust stable (`rustfmt`, `clippy`).
- Run the full CI verification suite from a clean clone:
  ```bash
  npm ci
  npm run typecheck
  npm run lint
  npm test
  npm run build
  cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
  cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
  cargo test --manifest-path src-tauri/Cargo.toml
  ```
- Launch development mode (`npm run tauri dev`) and verify production bundling (`APPLE_SIGNING_IDENTITY="-" npm run tauri build` -> `.app` / `.dmg` bundle with valid `icon.icns`).
- **Code Signing Note**: Signing `Overmark.app` *after* `npm run tauri build` does **not** repair the `.app` embedded inside the already-built `.dmg`. For clean local verification (so TCC Screen Recording permissions persist reliably and both the standalone `.app` and the mounted `.dmg` copy pass strict signature checks), use one of these workflows:
  - **Recommended (ad-hoc sign before Tauri assembles the `.dmg`)**:
    ```bash
    APPLE_SIGNING_IDENTITY="-" npm run tauri build
    codesign --verify --deep --strict src-tauri/target/release/bundle/macos/Overmark.app
    ```
    Mount the generated `.dmg` and run `codesign --verify --deep --strict` on the mounted `Overmark.app` as well.
  - **Alternative (two-step `.app` -> sign -> verify -> package DMG from signed `.app`)**:
    ```bash
    npm run tauri build -- --bundles app
    codesign --force --deep --sign - src-tauri/target/release/bundle/macos/Overmark.app
    codesign --verify --deep --strict src-tauri/target/release/bundle/macos/Overmark.app
    ```
    Package any local DMG from that signed `Overmark.app`.
  - Public distribution still requires an Apple Developer ID certificate and notarization (`notarytool`).

### 2. Stdio MCP Server (`overmark --mcp`) & macOS Unix Socket IPC
- Run `overmark --mcp` directly (or connect it from Claude Desktop / Cursor / Codex CLI / Antigravity) while no Overmark daemon is running:
  - Send JSON-RPC `initialize` -> verify protocol version, `serverInfo`, and `instructions` with **zero** non-JSON output on `stdout`.
  - Send `tools/list` -> verify all **6 tools** are advertised (`capture_screen`, `draw_annotations`, `get_overlay_state`, `clear_overlay`, `dismiss_annotation`, `set_overlay_interactive`).
  - Call `get_overlay_state` while stopped -> verify `{ "running": false, "annotation_count": 0 }` without starting the daemon.
  - Call `draw_annotations` -> verify Overmark automatically spawns its background overlay daemon, connects over the `getpeereid`-verified macOS Unix socket (`< 96` byte path), and renders the annotations cleanly on screen.
  - Call `dismiss_annotation`, `set_overlay_interactive`, and `clear_overlay` -> verify each updates the live overlay immediately.

### 3. macOS Screen Recording Permission & Capture Recovery
- Trigger `capture_screen` via MCP before granting Screen Recording permission: verify a clear, actionable macOS error message is returned in the MCP tool result (referencing `System Settings -> Privacy & Security -> Screen & System Audio Recording`) without crashing the daemon.
- Grant Screen Recording permission, restart Overmark, and confirm `capture_screen` returns a valid JPEG image + metadata (`width`, `height`, `surface_tone`, `with_grid: true`).

### 4. Transparent Click-Through Overlay, Dragging & Multi-Display / Retina
- Trigger both built-in demos (from Settings -> **MCP Setup** or tray menu: `Demo: UI Arrows` & `Demo: Math (KaTeX)`).
- Verify the fullscreen overlay sits cleanly over the menu bar / notch area with 1:1 coordinate alignment (no ~24–38pt vertical offset on standard or notched MacBooks).
- Verify clicks and scrolling pass through empty overlay areas to underlying apps (Safari, Preview, VS Code, System Settings).
- Hover over a `CalloutCard` and an `ArrowLabel`: verify the 40ms hit-tester smoothly enables dragging, copying, and dismissing without flickering or locking up, and click-through immediately resumes when moving away or dismissing all notes.
- Test on Retina (`scaleFactor = 2.0`) and, if available, multi-display / Spaces / full-screen app setups.

### 5. Capture Self-Exclusion (`NSWindow.sharingType = .none`)
- Keep visible annotations on screen (e.g., `Demo: UI Arrows` or `draw_annotations`) with **"Exclude overlay from screenshots"** enabled in Settings -> **Capture & Privacy**.
- Call `capture_screen` again via MCP and inspect the returned JPEG to verify the overlay never ghosts or appears in the screenshot (expected: 0% ghosting).
- Toggle **"Exclude overlay from screenshots"** off and back on in Settings, click **Save Changes**, and verify `update_capture_exclusion` takes effect live without resetting overlay position or click-through.

### 6. Pure-MCP Settings UI, Tray Menu & Global Shortcuts
- Open Settings (`overmark --settings` or tray menu -> `Settings...`):
  - **MCP Setup tab**: verify the 1-Click Copy JSON snippet works for both **Exact Path** and **PATH (`"overmark"`)** toggles with instant `"Copied!"` feedback, and verify the Live Overlay Controls (`Demo: UI Arrows`, `Demo: Math (KaTeX)`, `Toggle Interactive`, `Clear Overlay`) update `annotation_count` and `Click-Through / Interactive Lock` live.
  - **Capture & Privacy tab**: verify `Exclude overlay from screenshots`, `Burn invisible 0..1000 coordinate grid into captures`, and `Protected Apps (Screenshot Block)` (including the honest macOS status notice that active blocking is currently Hyprland/Sway-only while the list is saved).
  - **Shortcuts & System tab**: verify shortcuts display `Cmd` (not `Ctrl`) on macOS, platform capabilities are accurate, and `Quit Overmark` cleanly shuts down the app and removes the Unix socket.
- Verify global shortcuts:
  - `Cmd + Shift + X` — Clear all on-screen annotations
  - `Cmd + Shift + I` — Toggle full overlay interaction lock
- Verify tray icon menu actions (`Clear Overlay`, `Toggle Interaction`, `Demo: UI Walkthrough`, `Demo: Math Derivation`, `Settings...`, `Quit Overmark`).

### 7. KaTeX `Caveat` Handwritten Math Rendering (Dark + Light)
- Verify `Demo: Math (KaTeX)` and live LaTeX derivations via `draw_annotations` render cleanly in `Caveat` handwriting with intact structural symbols (`\frac`, `\sqrt`, delimiters, Greek letters).
- Test over both **dark surfaces** (e.g., dark IDE/terminal) and **light surfaces** (e.g., white PDF/browser page) via `capture_screen` -> `draw_annotations` to confirm automatic `surface_tone` detection and crisp dark/light halos.

---

## Report Template (`qa-feedback/macos/REPORT.md`)

```markdown
# macOS QA Report

- **Date:** YYYY-MM-DD
- **macOS Version & Arch:** e.g. macOS 15.x (Apple Silicon M-series / Intel)
- **Display Setup:** e.g. 14" Liquid Retina XDR (notched, 2x) / external 4K
- **MCP Client(s) Tested:** e.g. Claude Desktop / Cursor / Codex CLI / Raw Stdio JSON-RPC

## Summary
- Overall verdict: PASS / PASS WITH ISSUES / FAIL
- Build & CI checks: PASS / FAIL

## Findings

| Severity | Area | Summary | Repro / Evidence |
| --- | --- | --- | --- |
| P0 / P1 / P2 | ... | ... | ... |

## Checklist Results
1. Clean Build, CI Parity & Code Signing: PASS / FAIL
2. Stdio MCP Server & macOS Unix Socket IPC: PASS / FAIL
3. Screen Recording Permission & Capture Recovery: PASS / FAIL
4. Transparent Overlay, Retina & Dragging: PASS / FAIL
5. Capture Self-Exclusion (`NSWindow.sharingType = .none`): PASS / FAIL
6. Pure-MCP Settings UI, Tray & Global Shortcuts: PASS / FAIL
7. KaTeX `Caveat` Math (Dark + Light): PASS / FAIL

## Notes & UX Polish Suggestions
- ...
```
