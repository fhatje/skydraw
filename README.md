# Overmark

> Let AI show what it means, not just describe it. Overmark enables your AI to draw and write directly on your screen.

![Overmark drawing over a 3D CAD planetary gearbox, a physics PDF, a code editor, and a settings page](docs/media/demo.gif)

Asking an AI how to navigate dense CAD software, work through a physics paper, or find a buried setting usually gets you a wall of text ("click the third icon from the left…"). Overmark lets your AI point, circle, number steps, and write formulas directly over whatever app is open.

- **Never gets in your way.** Your clicks and scrolling pass straight through to the app underneath. Mark sequential steps (`1`, `2`, `3`) to vanish automatically as you click them.
- **Readable on any background.** Dark ink over bright PDFs and web pages, glowing neon over dark IDEs and 3D tools, switched automatically from the screen behind it.
- **Invisible to screenshots.** Overmark hides itself during screen capture so follow-up screenshots stay clean.
- **No extra chat, login, or API key.** It connects over MCP (`overmark --mcp`) to the vision-capable AI client you already use (Claude, Codex, Cursor, Antigravity, Zed, Cline).

![Light surface paper ink compared with dark surface neon lightboard over a quantum mechanics PDF](docs/media/light-vs-dark.png)

*Same physics lecture PDF in light and dark mode: Overmark detects the surface brightness and switches between paper ink and neon lightboard automatically.*

---

## Install

Prebuilt binaries are published only for platforms tested on real hardware (**macOS Apple Silicon** and **Linux `x86_64`**). Everything else builds cleanly from source, or you can hand it straight to your AI agent.

### macOS (Apple Silicon)

1. Download `Overmark_<version>_aarch64.dmg` from [GitHub Releases](https://github.com/fhatje/overmark/releases) and drag `Overmark.app` into `/Applications`.
2. Release builds are currently ad-hoc signed (not notarized with an Apple Developer ID), so remove the quarantine flag once:
   ```bash
   xattr -cr /Applications/Overmark.app
   ```
3. Point your MCP client to `/Applications/Overmark.app/Contents/MacOS/overmark` with `["--mcp"]`.
4. On the first capture, allow Screen Recording in **System Settings -> Privacy & Security -> Screen & System Audio Recording** and restart Overmark.

### Linux (`x86_64`, tested on Arch / Omarchy + Hyprland)

1. Download `overmark-<version>-linux-x86_64.tar.gz` from [GitHub Releases](https://github.com/fhatje/overmark/releases) (built on Ubuntu 22.04 for broad glibc compatibility):
   ```bash
   tar -xzf overmark-*-linux-x86_64.tar.gz
   mkdir -p ~/.local/bin
   install -m 0755 overmark-*-linux-x86_64/overmark ~/.local/bin/overmark
   ```
2. Make sure runtime libraries are installed: `webkit2gtk-4.1` and `gtk3` (plus `gtk-layer-shell` and `grim` on Wayland for native overlay and silent capture).

### Windows, Intel Mac, or any other OS: let your AI agent install it

You already have a coding or MCP agent running. Paste this into Claude Code, Codex, Cursor, or Antigravity:

```text
Clone https://github.com/fhatje/overmark, build Overmark from source for my OS, and register `overmark --mcp` in your MCP configuration so you can draw directly on my screen.
```

<details>
<summary>Manual build from source</summary>

Requires [Node.js](https://nodejs.org/) 20+, [Rust](https://rustup.rs/) stable, and the [Tauri v2 prerequisites](https://v2.tauri.app/start/prerequisites/) (Debian/Ubuntu: `pkg-config clang libclang-dev libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf libxdo-dev libxcb1-dev libxrandr-dev libdbus-1-dev libpipewire-0.3-dev libspa-0.2-dev libwayland-dev libegl-dev libgbm-dev libdrm-dev`).

```bash
git clone https://github.com/fhatje/overmark.git
cd overmark
npm ci
```

- **Linux:**
  ```bash
  npm run build
  cargo build --manifest-path src-tauri/Cargo.toml --release --features tauri/custom-protocol
  install -m 0755 src-tauri/target/release/overmark ~/.local/bin/overmark
  ```
- **macOS (ad-hoc signed `.app` + `.dmg`):**
  ```bash
  APPLE_SIGNING_IDENTITY="-" npm run tauri build
  ```
- **Windows (or dev mode on any OS):**
  ```bash
  npm run tauri build
  # or: npm run tauri dev
  ```

</details>

---

## Connect to Your AI (MCP)

Add Overmark to your MCP client configuration (on macOS with the DMG, replace `"overmark"` with `"/Applications/Overmark.app/Contents/MacOS/overmark"`):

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

Run `overmark --settings` anytime to copy the exact resolved path snippet or test the built-in UI and Math demos.

### MCP Tools

| Tool | What it does |
| --- | --- |
| `capture_screen` | Captures the active monitor as JPEG with an optional invisible `0..1000` coordinate grid, detects light/dark tone, excludes Overmark's overlay, and reports whether `excluded_apps` is enforced. |
| `draw_annotations` | Draws curved arrows, highlights, step badges, and Markdown/KaTeX notes (`0..1000` coords). Supports `dismiss_on_click` + shared `group` for step-by-step clicking and per-workspace scoping on Hyprland. |
| `get_overlay_state` | Reads current overlay state without launching the daemon. |
| `clear_overlay` | Clears all annotations across workspaces. |
| `dismiss_annotation` | Removes one annotation by `id`. |
| `set_overlay_interactive` | Locks or unlocks full overlay interaction for dragging or copying notes. |

---

## Shortcuts & CLI

- `Cmd/Ctrl + Shift + X`: clear all annotations
- `Cmd/Ctrl + Shift + I`: toggle overlay interaction lock (drag/copy/dismiss notes)
- CLI control (great for Hyprland/Wayland keybinds): `overmark --clear`, `overmark --toggle-interact`, `overmark --settings`, `overmark --demo-ui`, `overmark --demo-math`, `overmark --status`, `overmark --quit`.

---

## Privacy & Security

- **No network code, no accounts, no API keys.** Overmark does not include an HTTP client (`reqwest` is not even in the build), makes zero outbound network requests, sends zero telemetry, and stores no credentials. It communicates strictly over a local, authenticated IPC channel (`SO_PEERCRED`/`getpeereid` Unix socket on Linux/macOS; per-process random-token loopback TCP on Windows) with the MCP client you already run.
- **Protected apps.** Password managers (`1Password`, `Bitwarden`, `KeePassXC`, configurable in Settings) block screenshots fail-closed on Hyprland and Sway. Settings are saved on all platforms; active enforcement on macOS, Windows, and X11 is planned.
- **Visual only.** Overmark never clicks, types, or runs actions on your behalf.

---

## Platform Status

| Platform | Prebuilt | Tested |
| --- | --- | --- |
| **macOS (Apple Silicon)** | `Overmark_<ver>_aarch64.dmg` | Verified |
| **Linux (`x86_64`, Hyprland / Wayland)** | `overmark-<ver>-linux-x86_64.tar.gz` | Verified (Arch / Omarchy) |
| **Linux (Sway / X11 / ARM64), macOS (Intel), Windows** | Build from source | Community / untested |

## Contributing & License

Contributions and bug reports are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md). Licensed under the [MIT License](LICENSE).
