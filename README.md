# Overmark

> A lightweight, MIT-licensed desktop companion that sees your screen and draws thick arrows, highlights, and step-by-step explanations (including LaTeX math derivations) directly on top of what you're looking at — like a teacher or tech-support friend sitting right next to you.

Built with **Tauri v2** (Rust + React/TypeScript + Tailwind + KaTeX) for **macOS, Windows, and Linux**.

## Highlights (v0.1.0)

- **Click-through transparent overlay**: Annotations float over PDFs, system settings, browsers, and IDEs without blocking your clicks or scrolling, while hoverable cards and arrow labels remain directly draggable.
- **Rich visual primitives**: Thick curved marker arrows with edge-snapping and animated drawing, boxes/circles/underlines, numbered step badges, and crisp **KaTeX math derivation cards** with collision avoidance and adaptive dark/light ink palettes.
- **Compact floating prompt bar**: Switch between `Ask` (on-demand Q&A with multi-turn session memory) and `Guide` (interactive step-by-step guidance with screen-change polling).
- **Zero-setup local & CLI vision backends**: Works out of the box with a logged-in **Codex CLI**, local **Ollama**, or **LM Studio / OpenAI-compatible** local vision endpoints, plus a built-in **MCP server** (`overmark --mcp`).
- **Privacy-first architecture**: Zero telemetry, no intermediary servers, visible capture indicator, instant cancel/clear shortcuts, overlay self-exclusion from screenshots, and `excluded_apps` capture blocking (currently actively enforced on **Hyprland and Sway**; saved on all platforms).

### Planned (Not Yet Active in v0.1.0)

- Cloud BYOK API keys (Google Gemini, OpenAI, Anthropic) & OAuth Device-Code / PKCE login flows, with native OS keychain credential storage for cloud credentials
- Modular dictation / Voice (local `whisper.cpp` and cloud STT)
- Continuous `Watch` mode
- Active `excluded_apps` window-list enforcement on X11, macOS, and Windows (Hyprland & Sway are active in v0.1.0)
- Customizable marker styles and font scale controls

## Quickstart (Development)

### Prerequisites
- [Node.js](https://nodejs.org/) 20+
- [Rust](https://rustup.rs/) stable toolchain
- Platform prerequisites for [Tauri v2](https://v2.tauri.app/start/prerequisites/)

### macOS Quickstart
1. Install Xcode Command Line Tools, Node.js 20+, and Rust stable:
   ```bash
   xcode-select --install
   ```
2. Clone the repository, install dependencies, and run in dev mode or build a `.app` / `.dmg` bundle:
   ```bash
   npm ci
   npm run tauri dev
   # Production bundle:
   npm run tauri build
   ```
3. **macOS Permissions**:
   - **Screen Recording**: When you submit your first prompt, macOS prompts for Screen Recording access (`System Settings -> Privacy & Security -> Screen & System Audio Recording`). Grant permission to your terminal (for `tauri dev`) or `Overmark.app`, then restart the app.
   - **Global Shortcuts**: Default shortcuts (`Cmd+Shift+Space`, `Cmd+Shift+X`, `Cmd+Shift+I`) register via native macOS hotkeys; if another app claims a shortcut, or if macOS prompts for Input Monitoring / Accessibility depending on your setup, adjust or grant access in System Settings.
   - **Note on `--mcp`**: Stdio MCP mode (`overmark --mcp`) currently relies on the Linux Unix control socket daemon and is not yet active on macOS or Windows.

### Run locally (All Platforms)
```bash
npm ci
npm run tauri dev
```

### Run checks & tests
```bash
npm run typecheck
npm run lint
npm test
npm run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

## Global Shortcuts (Defaults)

| Shortcut | Action |
| --- | --- |
| `Cmd/Ctrl + Shift + Space` | Show / hide Prompt Bar |
| `Cmd/Ctrl + Shift + X` | Clear all on-screen annotations |
| `Cmd/Ctrl + Shift + I` | Toggle overlay interaction (copy/dismiss math cards) |

## MCP Server (`overmark --mcp`)

Connect any MCP-capable chat client (Antigravity, Claude, Codex, Cursor, Orca) directly to Overmark over Stdio JSON-RPC 2.0 so the assistant can inspect your screen and draw live annotations on your desktop overlay. When invoked, the MCP server automatically launches Overmark in background `--no-bar` mode (overlay + tray + control socket, Prompt Bar hidden until toggled) if no instance is already running.

> **Platform support:** `overmark --mcp` and socket CLI flags are currently supported on **Linux** (via `$XDG_RUNTIME_DIR/overmark.sock`). Cross-platform IPC support for macOS and Windows is planned.

### Client Configuration Example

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

### Exposed Tools

| Tool | Purpose |
| --- | --- |
| `capture_screen` | Captures the active monitor as JPEG (`image/jpeg`) with optional 0..1000 coordinate reference grid (`with_grid`, `max_width`), respecting `excluded_apps` privacy rules and overlay self-exclusion. |
| `draw_annotations` | Draws `arrow`, `highlight`, `step_badge`, and Markdown/KaTeX `callout` annotations on the overlay using normalized 0..1000 coordinates (`op`, `annotations`, `remove_ids`, `summary`, `surface_tone`). |
| `get_overlay_state` | Reads the current overlay snapshot and runtime status without starting the daemon. |
| `clear_overlay` | Clears all active on-screen annotations (no-op if not running). |
| `dismiss_annotation` | Removes a single annotation by `id`. |
| `set_overlay_interactive` | Toggles full overlay interaction lock (`interactive: true/false`) vs. click-through. |

## Architecture

```text
src/                 # Frontend (3 Tauri windows: prompt-bar, overlay, settings)
  schema/            # Shared Annotation Protocol (Zod + TS)
  components/        # Arrow, Highlight, StepBadge, KaTeX MathCard
  lib/               # Normalized 0..1000 coordinate mapping & collision avoidance
src-tauri/           # Rust Core (Tauri v2)
  src/annotations/   # Serde protocol types, state store, patch & demo scenes
  src/platform/      # OS-specific overlay click-through & capture self-exclusion
  src/config/        # Non-secret user settings
  src/commands/      # Tauri IPC commands
```

### Platform Notes
- **macOS**: Native click-through transparent overlay and capture self-exclusion (`NSWindow.sharingType = .none`). Requires Screen Recording permission once screen capture is enabled.
- **Windows**: Native click-through overlay and `WDA_EXCLUDEFROMCAPTURE` self-exclusion.
- **Linux**:
  - **Wayland (Hyprland, Sway, River, niri, wlroots / Omarchy)**: Native `zwlr_layer_shell_v1` overlay & floating prompt bar via runtime-loaded `gtk-layer-shell`, exact per-widget click-through via `cairo::Region` (`wl_surface.set_input_region`, zero cursor polling), fast silent capture via `grim` (with automatic `xcap`/PipeWire fallback) + frame-synchronized capture self-exclusion, and a single-instance Unix control socket (`$XDG_RUNTIME_DIR/overmark.sock`) for compositor hotkeys:
    ```bash
    overmark --toggle-bar
    overmark --clear
    overmark --toggle-interact
    ```
  - **X11**: Full click-through overlay via `cairo::Region`/XShape, `xcap` capture with self-exclusion, and native global shortcuts.

## Contributing & Security

- Contributions are welcome! See [CONTRIBUTING.md](CONTRIBUTING.md).
- For security or privacy issues, please read [SECURITY.md](SECURITY.md).
- Licensed under the [MIT License](LICENSE).
