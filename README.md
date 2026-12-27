# Overmark

> Let AI show what it means, not just describe it. Overmark enables your AI to draw and write directly on your screen.

Overmark is a lightweight, MIT-licensed **pure MCP desktop overlay** for **Linux, macOS, and Windows**, built with **Tauri v2** (Rust + React/TypeScript + Tailwind + KaTeX).

Your existing AI chat client (Claude Desktop, Cursor, Antigravity, Codex CLI, Zed, Cline, or any vision-capable MCP client) brings the model, login, and conversation. Overmark gives it eyes (`capture_screen`) and a transparent, click-through lightboard pen (`draw_annotations`) for curved hand-drawn arrows, highlights, numbered step badges, and handwritten `Caveat` KaTeX math right over any window.

## Highlights

- **Pure MCP architecture, zero lock-in**: No built-in chat box, no accounts, no API keys, and no embedded LLM client inside Overmark. Connect Overmark once via Stdio MCP (`overmark --mcp`) and use whichever vision model your MCP client already supports.
- **Click-through transparent lightboard overlay**: Annotations float over PDFs, system settings, browsers, and IDEs without blocking your clicks or scrolling, while hoverable callout cards and arrow labels remain directly draggable.
- **Rich visual primitives**: Thick curved marker arrows with outer-edge snapping and smooth draw-in animation, boxes/circles/underlines, viewport-safe numbered step badges, and handwritten **`Caveat` KaTeX math cards** with collision avoidance and adaptive dark/light ink palettes.
- **Cross-platform local IPC**: Works across Linux, macOS, and Windows — `overmark --mcp` communicates with the local overlay daemon over an authenticated local endpoint and starts the background daemon automatically when needed.
- **Privacy-first by design**: Zero telemetry, no network calls inside Overmark, overlay self-exclusion from screenshots, and fail-closed `excluded_apps` screenshot blocking (actively enforced on **Hyprland and Sway**; saved on all platforms).

## MCP Setup (`overmark --mcp`)

Add Overmark to your MCP client configuration:

```json
{
  "mcpServers": {
    "overmark": {
      "command": "overmark",
      "args": ["--mcp"]
    }
  }
}
```

> **Tip:** If `overmark` is not on your `PATH`, open **Overmark Settings -> MCP Setup** (or run `overmark --settings`) to copy the ready-to-paste JSON snippet with the exact resolved binary path.

### Exposed MCP Tools (6)

| Tool | Purpose |
| --- | --- |
| `capture_screen` | Captures the active monitor as JPEG (`image/jpeg`) with a normalized `0..1000` coordinate reference grid by default (`with_grid`, `max_width`), automatically detects dark/light `surface_tone`, excludes Overmark's own overlay, and reports `excluded_apps_enforced` (`excluded_apps` blocking is actively enforced on Linux Hyprland/Sway; not yet enforced on macOS/Windows). |
| `draw_annotations` | Draws curved `arrow`, `highlight`, `step_badge`, and Markdown/KaTeX `callout` annotations directly onto the transparent click-through overlay using `0..1000` coordinates (`op`, `annotations`, `remove_ids`, `summary`, `surface_tone`). |
| `get_overlay_state` | Returns the current overlay snapshot and runtime status without starting the daemon if it is not running. |
| `clear_overlay` | Clears all active on-screen annotations (safe no-op if the daemon is not running). |
| `dismiss_annotation` | Removes a single annotation by its `id`. |
| `set_overlay_interactive` | Toggles full overlay interaction lock (`interactive: true/false`) vs. smart click-through. |

### Cross-Platform Local IPC

`overmark --mcp` speaks newline-delimited JSON-RPC 2.0 over `stdin`/`stdout` (never printing logs to `stdout`) and talks to the local Overmark overlay daemon over a strictly local, authenticated IPC channel:

- **Linux & macOS**: `0600` Unix domain socket inside a user-owned `0700` directory (`$XDG_RUNTIME_DIR/overmark.sock`, or a short user-private fallback on macOS), verified per connection via `SO_PEERCRED` (Linux) or `getpeereid` (macOS).
- **Windows**: Ephemeral `127.0.0.1:0` loopback TCP listener authenticated by a per-process 32-byte random hex token written atomically to `%LOCALAPPDATA%\Overmark\ipc.json`.

## Quickstart

### Prerequisites
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/) stable toolchain
- Platform prerequisites for [Tauri v2](https://v2.tauri.app/start/prerequisites/)

### Build & Run (Linux, macOS, Windows)
```bash
npm ci
npm run tauri dev
# Production bundle:
npm run tauri build
```

Launching `overmark` runs the transparent click-through overlay, system tray, and local IPC daemon silently in the background. Open the Settings window from the tray menu or with `overmark --settings` to copy your MCP client snippet or test the built-in UI Arrows and KaTeX Math demos.

### macOS Permissions & Code Signing
- **Screen Recording**: The first `capture_screen` call triggers macOS Screen Recording permission (`System Settings -> Privacy & Security -> Screen & System Audio Recording`). Grant access to `Overmark.app` (or your terminal for `tauri dev`) and restart the app.
- **Local Verification Signing**: Signing `Overmark.app` *after* `npm run tauri build` does **not** repair the `.app` embedded inside the already-built `.dmg`. For clean local verification (persistent TCC permissions and strict signature verification on both the `.app` and the mounted `.dmg`), use one of these workflows:
  - **Recommended (ad-hoc sign before Tauri assembles the `.dmg`)**:
    ```bash
    APPLE_SIGNING_IDENTITY="-" npm run tauri build
    codesign --verify --deep --strict src-tauri/target/release/bundle/macos/Overmark.app
    ```
    Then mount the generated `.dmg` and verify the mounted `Overmark.app` with `codesign --verify --deep --strict` as well.
  - **Two-step (`.app` bundle -> sign -> verify -> package DMG from the signed `.app`)**:
    ```bash
    npm run tauri build -- --bundles app
    codesign --force --deep --sign - src-tauri/target/release/bundle/macos/Overmark.app
    codesign --verify --deep --strict src-tauri/target/release/bundle/macos/Overmark.app
    ```
    Package any local DMG from that signed `Overmark.app` rather than from an unsigned build.
- **Public Releases**: Ad-hoc signing (`-`) is for local verification only; distributable macOS builds still require an Apple Developer ID certificate and notarization via `notarytool`.

### Run Checks & Tests
```bash
npm ci --dry-run
npm run typecheck
npm run lint
npm test
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

## Global Shortcuts & CLI

| Shortcut | Action |
| --- | --- |
| `Cmd/Ctrl + Shift + X` | Clear all on-screen annotations |
| `Cmd/Ctrl + Shift + I` | Toggle full overlay interaction lock (drag/copy/dismiss notes) |

### CLI Control Flags
```bash
overmark --mcp              # Run as Stdio MCP server (JSON-RPC 2.0)
overmark --settings         # Open Settings window (starts daemon if needed)
overmark --clear            # Clear all active annotations
overmark --toggle-interact  # Toggle overlay interaction lock
overmark --demo-ui          # Load UI arrow walkthrough demo
overmark --demo-math        # Load KaTeX math derivation demo
overmark --status           # Print runtime status as JSON
overmark --quit             # Quit the running instance
```

## Privacy

- **Zero accounts, zero API keys, zero telemetry**: Overmark does not include an LLM client, does not store credentials, and never phones home.
- **Overlay self-exclusion**: Overmark excludes its own overlay from screenshots (`NSWindow.sharingType = .none` on macOS, `WDA_EXCLUDEFROMCAPTURE` on Windows, and frame-synchronized capture masking on Linux) so your AI never sees stale annotations in follow-up captures.
- **Protected apps (`excluded_apps`)**: Configure sensitive apps (default: `1Password`, `Bitwarden`, `KeePassXC`) in **Settings -> Capture & Privacy**. Actively enforced fail-closed on **Hyprland and Sway**; saved on all platforms.
- **Visual-only guidance**: Overmark never clicks, types, or executes UI actions on your behalf.

## Architecture

```text
src/                 # Frontend (2 Tauri windows: overlay, settings)
  schema/            # Shared Annotation Protocol (Zod + TS)
  components/        # Arrow, Highlight, StepBadge, KaTeX CalloutCard
  lib/               # Normalized 0..1000 coordinate mapping, sketch paths & layout
src-tauri/           # Rust Core (Tauri v2)
  src/annotations/   # Serde protocol types, state store, patch & demo scenes
  src/capture/       # Cross-platform screen capture, grid overlay & surface-tone detection
  src/platform/      # OS overlay click-through, self-exclusion, local IPC & Stdio MCP server
  src/config/        # Non-secret user preferences (config.json)
  src/commands/      # Tauri IPC commands
```

### Platform Notes
- **macOS**: Native transparent click-through overlay covering the full display (including menu bar / notch area for 1:1 coordinate alignment), 40ms hover hit-tester for instant dragging, `NSWindow.sharingType = .none` capture self-exclusion, and `getpeereid`-verified Unix socket IPC.
- **Windows**: Native click-through overlay, 40ms hover hit-tester, `WDA_EXCLUDEFROMCAPTURE` self-exclusion, and token-authenticated loopback TCP IPC (`%LOCALAPPDATA%\Overmark\ipc.json`).
- **Linux**:
  - **Wayland (Hyprland, Sway, River, niri, wlroots / Omarchy)**: Native `zwlr_layer_shell_v1` overlay via runtime-loaded `gtk-layer-shell`, exact per-widget click-through via `cairo::Region` (`wl_surface.set_input_region`, zero cursor polling), fast silent capture via `grim` (with automatic `xcap`/PipeWire fallback) + frame-synchronized capture masking, and compositor hotkey support via the `SO_PEERCRED`-verified Unix socket:
    ```bash
    overmark --clear
    overmark --toggle-interact
    overmark --settings
    ```
  - **X11**: Full click-through overlay via `cairo::Region`/XShape, `xcap` capture with self-exclusion, and native global shortcuts.

## Roadmap

- Interactive multi-step guiding via an MCP `wait_for_screen_change` tool
- Active `excluded_apps` window-list enforcement on macOS, Windows, and X11
- Customizable marker styles and font scale controls

## Contributing & Security

- Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md).
- For security or privacy issues, please read [SECURITY.md](SECURITY.md).
- Licensed under the [MIT License](LICENSE).
