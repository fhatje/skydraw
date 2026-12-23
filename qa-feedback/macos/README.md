# macOS QA & Verification Guide

This folder tracks manual and agent-assisted QA passes for **Overmark on macOS** (Apple Silicon and Intel).

## Where to Write Feedback

- Write your structured QA report and critique to **`qa-feedback/macos/REPORT.md`**.
- Keep any local desktop screenshots strictly inside **`qa-feedback/macos/screenshots/`** (this directory is gitignored in `.gitignore` so private desktop captures are never committed to public GitHub).
- Never include usernames, hostnames, absolute home paths (`/Users/...`), API keys, tokens, or personal window contents in `REPORT.md`.

## macOS Test Checklist

### 1. Clean Build & CI Parity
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
- Launch development mode (`npm run tauri dev`) and verify production bundling (`npm run tauri build` -> `.app` / `.dmg` bundle with valid `icon.icns`).

### 2. macOS Permissions (Screen Recording & Recovery)
- Trigger a capture before granting Screen Recording permission: verify a clear, actionable macOS error message appears in the Prompt Bar (referencing `System Settings -> Privacy & Security -> Screen & System Audio Recording`) without crashing or wedging `busy`.
- Grant Screen Recording permission, restart Overmark, and confirm capture immediately succeeds.
- Verify cancelling an in-flight turn (`Esc` or Stop button) cleanly resets status and input focus.

### 3. Transparent Click-Through Overlay, Dragging & Multi-Display / Retina
- Load both built-in demos (Sparkles button -> UI Arrow Walkthrough & PDF Math Derivation).
- Verify the fullscreen overlay sits cleanly over the menu bar / notch area with 1:1 coordinate alignment (no ~24–38pt vertical offset on standard or notched MacBooks).
- Verify clicks and scrolling pass through empty overlay areas to underlying apps (Safari, Preview, VS Code, System Settings).
- Hover over a `CalloutCard` and an `ArrowLabel`: verify the 40ms hit-tester smoothly enables dragging, copying, and dismissing without flickering or locking up, and click-through immediately resumes when moving away or dismissing all notes.
- Test on Retina (`scaleFactor = 2.0`) and, if available, multi-display / Spaces / full-screen app setups.

### 4. Capture Self-Exclusion (`NSWindow.sharingType = .none`)
- Keep visible annotations on screen (e.g., Demo UI or an Ask answer) with **"Exclude overlay from screenshots"** enabled in Settings.
- Submit a second prompt and inspect whether the overlay or Prompt Bar ever ghosts or re-appears in subsequent captures (expected: 0% ghosting).
- Toggle **"Exclude overlay from screenshots"** off and back on in Settings and verify `update_capture_exclusion` takes effect live without resetting overlay position or click-through.

### 5. Floating Prompt Bar, Modes, Shortcuts & Settings Sync
- Verify the Prompt Bar launches cleanly below the menu bar (including notched MacBook displays), is draggable via the grip handle (including directly over the grip icon), and auto-focuses its text input on open/toggle.
- Test **Ask** mode (single question + multi-turn follow-up + `↑`/`↓` prompt history) and **Guide** mode (step progression, Pause/Resume, manual Next Step, Stop Guide).
- Verify global shortcuts:
  - `Cmd + Shift + Space` — Show / hide Prompt Bar
  - `Cmd + Shift + X` — Clear overlay & reset session memory
  - `Cmd + Shift + I` — Toggle full overlay interaction lock
- Verify tray icon menu actions and Settings <-> Prompt Bar live synchronization (changing model in Prompt Bar reflects in Settings, and vice versa).

### 6. KaTeX `Caveat` Handwritten Math Rendering
- Verify the PDF Math Derivation demo and live LaTeX derivations render cleanly in `Caveat` handwriting with intact structural symbols (`\frac`, `\sqrt`, delimiters, Greek letters).
- Test over both **dark surfaces** (e.g., dark IDE/terminal) and **light surfaces** (e.g., white PDF/browser page) to confirm adaptive surface-tone contrast and crisp halos.

### 7. Vision Backend Discovery & `--mcp` Behavior on macOS
- Verify automatic discovery of local backends:
  - **Codex CLI** (`PATH`, `/opt/homebrew/bin/codex`, `/usr/local/bin/codex`, `~/.local/bin/codex`, `~/.npm-global/bin/codex`, `~/.volta/bin/codex`)
  - **Ollama** (`http://127.0.0.1:11434`)
  - **LM Studio / OpenAI-compatible** (`http://127.0.0.1:1234/v1`)
- Verify `overmark --help` prints accurate macOS help and `overmark --mcp` exits cleanly with a clear message noting that `--mcp` is currently Linux-only (pending cross-platform IPC support).

---

## Report Template (`qa-feedback/macos/REPORT.md`)

```markdown
# macOS QA Report

- **Date:** YYYY-MM-DD
- **macOS Version & Arch:** e.g. macOS 15.x (Apple Silicon M-series / Intel)
- **Display Setup:** e.g. 14" Liquid Retina XDR (notched, 2x) / external 4K
- **Backend(s) Tested:** e.g. Codex CLI / Ollama / LM Studio

## Summary
- Overall verdict: PASS / PASS WITH ISSUES / FAIL
- Build & CI checks: PASS / FAIL

## Findings

| Severity | Area | Summary | Repro / Evidence |
| --- | --- | --- | --- |
| P0 / P1 / P2 | ... | ... | ... |

## Checklist Results
1. Clean Build & CI Parity: PASS / FAIL
2. macOS Permissions: PASS / FAIL
3. Transparent Overlay, Retina & Dragging: PASS / FAIL
4. Capture Self-Exclusion: PASS / FAIL
5. Prompt Bar, Modes, Shortcuts & Settings: PASS / FAIL
6. KaTeX `Caveat` Math (Dark + Light): PASS / FAIL
7. Backend Discovery & `--mcp` CLI Behavior: PASS / FAIL

## Notes & UX Polish Suggestions
- ...
```
