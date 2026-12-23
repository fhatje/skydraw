# Security & Privacy Policy

Because Overmark captures your screen when activated, security and privacy are core architectural priorities.

## Privacy Guarantees (v0.1.0)

- **No telemetry**: Overmark sends zero analytics or usage telemetry.
- **Direct local & CLI communication**: In v0.1.0, active vision backends are your logged-in **Codex CLI** and local **Ollama** / **LM Studio** (OpenAI-compatible) endpoints — requests go directly to the backend you select with no Overmark intermediary server.
- **No plaintext secrets**: v0.1.0 does not store any API keys or OAuth tokens on disk (only local/CLI backends are active, and `config.json` contains exclusively non-secret preferences). Planned cloud BYOK API keys and OAuth flows will store credentials strictly in the operating system's native keychain (macOS Keychain, Windows Credential Manager, Linux Secret Service) — never in plaintext config files.
- **Explicit capture indicators & instant controls**: Active screen capture is surfaced visually in the Prompt Bar and system tray, with instant cancel (`Esc`) and clear shortcuts.
- **Self-exclusion & excluded apps**: On supported platforms, the overlay excludes itself from screenshots (`NSWindow.sharingType = .none` on macOS, `WDA_EXCLUDEFROMCAPTURE` on Windows, and frame-synchronized masking on Linux). Active `excluded_apps` window-list blocking is currently enforced on **Hyprland and Sway** (saved in config on all platforms; X11, macOS, and Windows enforcement is planned).
- **Hardened webviews**: All Tauri windows enforce a strict Content Security Policy (`object-src 'none'; base-uri 'none'; frame-ancestors 'none'`) and minimal per-window capability scopes. KaTeX rendering runs with `trust: false`, `maxSize: 10`, and `maxExpand: 200`.
- **Planned features**: Voice/STT (local Whisper & cloud STT), continuous `Watch` mode, and cloud BYOK/OAuth providers are not yet active in v0.1.0.

## Reporting a Vulnerability

If you discover a security vulnerability, please **do not** open a public GitHub issue. Instead, report it privately via GitHub Security Advisories on the repository so we can investigate and coordinate a fix before public disclosure.
