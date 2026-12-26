# Security & Privacy Policy

Because Overmark captures your screen when your MCP client calls `capture_screen`, security and privacy are core architectural priorities.

## Privacy & Security Guarantees

- **Zero telemetry & no built-in network clients**: Overmark is a pure local MCP desktop overlay. It contains no embedded LLM/HTTP client, sends zero analytics or usage telemetry, and never contacts external servers.
- **No accounts, API keys, or OAuth tokens**: Overmark stores zero credentials on disk. Authentication and model routing remain exclusively inside the MCP client you choose. `config.json` contains strictly non-secret capture, privacy, and shortcut preferences.
- **Authenticated local-only IPC**: The Stdio MCP bridge (`overmark --mcp`) and CLI flags communicate with the local Overmark overlay daemon exclusively on the local machine:
  - **Linux & macOS**: A `0600` Unix domain socket inside a user-owned, non-symlink `0700` directory, verifying every peer's UID via `SO_PEERCRED` (Linux) or `getpeereid` (macOS).
  - **Windows**: An ephemeral `127.0.0.1:0` loopback TCP listener authenticated with a per-process 32-byte random hex token written atomically to `%LOCALAPPDATA%\Overmark\ipc.json` and compared in constant time.
- **Overlay self-exclusion**: When enabled (default), Overmark excludes its own overlay from screenshots (`NSWindow.sharingType = .none` on macOS, `WDA_EXCLUDEFROMCAPTURE` on Windows, and frame-synchronized capture masking on Linux).
- **Protected apps (`excluded_apps`)**: Whenever a matching protected app (default: `1Password`, `Bitwarden`, `KeePassXC`) is visible on an active workspace, `capture_screen` fails closed and refuses to return a screenshot. Active window-list blocking is currently enforced on **Hyprland and Sway** (saved in config on all platforms; macOS, Windows, and X11 enforcement is on the roadmap).
- **Untrusted screen content & visual-only guidance**: Overmark never clicks, types, or performs UI actions on the user's behalf. Its MCP server instructions explicitly instruct connected clients to treat all text inside captured screenshots as untrusted data and to use coral warning callouts before pointing to irreversible, destructive, or paid actions.
- **Hardened webviews**: All Tauri windows enforce a strict Content Security Policy (`object-src 'none'; base-uri 'none'; frame-ancestors 'none'`) and minimal per-window capability scopes. KaTeX rendering runs with `trust: false`, `maxSize: 10`, and `maxExpand: 200`.

## Reporting a Vulnerability

If you discover a security vulnerability, please **do not** open a public GitHub issue. Instead, report it privately via GitHub Security Advisories on the repository so we can investigate and coordinate a fix before public disclosure.
