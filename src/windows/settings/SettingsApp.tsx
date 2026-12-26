import "@/styles/global.css";

import {
  Check,
  Copy,
  Eraser,
  Eye,
  Keyboard,
  MousePointerClick,
  Plug,
  Power,
  Save,
  ShieldCheck,
  Sigma,
  Sparkles,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { api, onStatusUpdate } from "@/lib/ipc";
import type { AppConfig, AppRuntimeState } from "@/schema/annotations";

type TabId = "mcp" | "capture" | "shortcuts";

async function copyToClipboard(text: string): Promise<boolean> {
  if (navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // Fallback below if WebView clipboard permission is unavailable
    }
  }
  try {
    const el = document.createElement("textarea");
    el.value = text;
    el.setAttribute("readonly", "");
    el.style.position = "fixed";
    el.style.opacity = "0";
    document.body.appendChild(el);
    el.select();
    const ok = document.execCommand("copy");
    document.body.removeChild(el);
    return ok;
  } catch {
    return false;
  }
}

export function SettingsApp() {
  const [tab, setTab] = useState<TabId>("mcp");
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [excludedAppsInput, setExcludedAppsInput] = useState("");
  const [runtime, setRuntime] = useState<AppRuntimeState | null>(null);
  const [useExactPath, setUseExactPath] = useState(true);
  const [copied, setCopied] = useState(false);
  const [isDirty, setIsDirty] = useState(false);
  const [savedBanner, setSavedBanner] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const dirtyRef = useRef(false);
  const copiedTimerRef = useRef<number | null>(null);
  const savedTimerRef = useRef<number | null>(null);

  useEffect(() => {
    let active = true;

    const loadFromBackend = (forceConfig: boolean) => {
      api
        .getRuntimeState()
        .then((rt) => {
          if (active) setRuntime(rt);
        })
        .catch(() => {});

      if (forceConfig || !dirtyRef.current) {
        api
          .getConfig()
          .then((cfg) => {
            if (!active) return;
            if (!forceConfig && dirtyRef.current) return;
            setConfig(cfg);
            setExcludedAppsInput(cfg.excluded_apps.join(", "));
            if (forceConfig) {
              dirtyRef.current = false;
              setIsDirty(false);
            }
          })
          .catch((e) => {
            if (active && forceConfig) setError(String(e));
          });
      }
    };

    loadFromBackend(true);

    const onWindowFocus = () => {
      loadFromBackend(false);
    };
    window.addEventListener("focus", onWindowFocus);

    const unlistenPromise = onStatusUpdate((next) => {
      if (!active) return;
      setRuntime(next);
    });

    return () => {
      active = false;
      window.removeEventListener("focus", onWindowFocus);
      unlistenPromise.then((fn) => fn()).catch(() => {});
      if (copiedTimerRef.current !== null) {
        window.clearTimeout(copiedTimerRef.current);
      }
      if (savedTimerRef.current !== null) {
        window.clearTimeout(savedTimerRef.current);
      }
    };
  }, []);

  if (!config) {
    return (
      <div className="flex h-screen items-center justify-center bg-slate-950 text-sm text-slate-400">
        Loading settings...
      </div>
    );
  }

  const update = <K extends keyof AppConfig>(key: K, value: AppConfig[K]) => {
    dirtyRef.current = true;
    setIsDirty(true);
    setConfig((prev) => (prev ? { ...prev, [key]: value } : prev));
  };

  const handleSave = async () => {
    setError(null);
    try {
      const normalizedApps = excludedAppsInput
        .split(",")
        .map((item) => item.trim())
        .filter((item) => item.length > 0);
      const nextConfig: AppConfig = {
        ...config,
        excluded_apps: normalizedApps,
      };
      const updated = await api.updateConfig(nextConfig);
      dirtyRef.current = false;
      setIsDirty(false);
      setConfig(updated);
      setExcludedAppsInput(updated.excluded_apps.join(", "));
      setSavedBanner(true);
      if (savedTimerRef.current !== null) {
        window.clearTimeout(savedTimerRef.current);
      }
      savedTimerRef.current = window.setTimeout(
        () => setSavedBanner(false),
        1800
      );
    } catch (e) {
      setError(String(e));
    }
  };

  const resolvedExe = runtime?.executable_path?.trim() || "overmark";
  const mcpCommand = useExactPath ? resolvedExe : "overmark";
  const mcpConfigJson = JSON.stringify(
    {
      mcpServers: {
        overmark: {
          command: mcpCommand,
          args: ["--mcp"],
        },
      },
    },
    null,
    2
  );

  const handleCopySnippet = async () => {
    setError(null);
    const ok = await copyToClipboard(mcpConfigJson);
    if (ok) {
      setCopied(true);
      if (copiedTimerRef.current !== null) {
        window.clearTimeout(copiedTimerRef.current);
      }
      copiedTimerRef.current = window.setTimeout(() => setCopied(false), 1800);
    } else {
      setError("Could not copy to clipboard — please select the snippet manually.");
    }
  };

  const runOverlayAction = async (action: () => Promise<unknown>) => {
    setError(null);
    try {
      await action();
    } catch (e) {
      setError(String(e));
    }
  };

  const isMac = runtime?.platform.os === "macos";
  const isWayland = Boolean(
    runtime?.platform.display_server.includes("wayland")
  );
  const formatShortcut = (accel: string) =>
    accel.replace("CmdOrCtrl", isMac ? "Cmd" : "Ctrl");

  const navItems: Array<{
    id: TabId;
    label: string;
    icon: typeof Plug;
  }> = [
    { id: "mcp", label: "MCP Setup", icon: Plug },
    { id: "capture", label: "Capture & Privacy", icon: Eye },
    { id: "shortcuts", label: "Shortcuts & System", icon: Keyboard },
  ];

  return (
    <div className="flex h-screen bg-slate-950 text-slate-100">
      {/* Sidebar */}
      <aside className="flex w-52 flex-col border-r border-white/10 bg-slate-900/50 p-3">
        <div className="mb-4 px-2 pt-1">
          <h1 className="text-sm font-bold tracking-tight text-white">
            Overmark
          </h1>
          <p className="text-[11px] text-slate-400">
            MCP Desktop Overlay · v0.1.0
          </p>
        </div>

        <nav className="flex-1 space-y-1">
          {navItems.map(({ id, label, icon: Icon }) => (
            <button
              key={id}
              type="button"
              onClick={() => setTab(id)}
              className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-left text-xs font-medium transition ${
                tab === id
                  ? "bg-amber-400/15 text-amber-300 ring-1 ring-amber-400/30"
                  : "text-slate-300 hover:bg-white/6 hover:text-white"
              }`}
            >
              <Icon className="h-4 w-4 shrink-0" />
              <span className="flex-1 truncate">{label}</span>
            </button>
          ))}
        </nav>

        <div className="mt-3 space-y-2">
          {runtime && (
            <div className="rounded-lg border border-white/10 bg-slate-950/70 p-2.5 text-[11px] text-slate-400">
              <div className="flex items-center gap-1.5 font-medium text-slate-200">
                <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
                <span className="truncate">
                  {runtime.platform.os} · {runtime.platform.display_server}
                </span>
              </div>
              <p className="mt-1 leading-snug">
                Click-through:{" "}
                {runtime.platform.click_through_supported
                  ? "Active"
                  : "Limited"}
              </p>
              <p className="leading-snug">
                Self-exclusion:{" "}
                {runtime.platform.capture_self_exclusion_supported
                  ? "Active"
                  : "Fallback"}
              </p>
              <p className="leading-snug">
                Protected apps:{" "}
                {runtime.platform.excluded_apps_supported
                  ? "Active"
                  : "Not enforced"}
              </p>
            </div>
          )}

          <button
            type="button"
            onClick={() => api.quitApp().catch(() => {})}
            className="flex w-full items-center justify-center gap-1.5 rounded-lg border border-white/10 bg-white/5 px-2.5 py-1.5 text-xs font-medium text-slate-300 transition hover:border-rose-400/40 hover:bg-rose-500/15 hover:text-rose-200"
          >
            <Power className="h-3.5 w-3.5" />
            Quit Overmark
          </button>
        </div>
      </aside>

      {/* Main content */}
      <main className="flex flex-1 flex-col overflow-hidden">
        <div className="flex-1 space-y-5 overflow-y-auto p-6">
          {tab === "mcp" && (
            <section className="space-y-4">
              <div>
                <h2 className="text-base font-semibold text-white">
                  Connect Any Vision MCP Client
                </h2>
                <p className="mt-0.5 text-xs leading-relaxed text-slate-400">
                  Overmark runs as a local Stdio MCP server (
                  <code className="rounded bg-white/8 px-1 py-0.5 font-mono text-[11px] text-amber-200">
                    overmark --mcp
                  </code>
                  ) for Claude Desktop, Cursor, Antigravity, Codex CLI, Zed,
                  Cline, and other MCP clients. Your AI client keeps the model,
                  login, and chat — zero accounts or API keys live inside
                  Overmark.
                </p>
              </div>

              {/* 1-Click Copy MCP Config Snippet */}
              <div className="space-y-2.5 rounded-xl border border-white/10 bg-slate-900/60 p-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <span className="text-xs font-semibold text-slate-200">
                    MCP Client Configuration
                  </span>
                  <div className="flex items-center gap-1.5">
                    <div className="inline-flex rounded-lg border border-white/10 bg-slate-950/80 p-0.5 text-[11px]">
                      <button
                        type="button"
                        onClick={() => setUseExactPath(true)}
                        className={`rounded-md px-2 py-0.5 font-medium transition ${
                          useExactPath
                            ? "bg-amber-400/20 text-amber-200"
                            : "text-slate-400 hover:text-slate-200"
                        }`}
                      >
                        Exact Path
                      </button>
                      <button
                        type="button"
                        onClick={() => setUseExactPath(false)}
                        className={`rounded-md px-2 py-0.5 font-medium transition ${
                          !useExactPath
                            ? "bg-amber-400/20 text-amber-200"
                            : "text-slate-400 hover:text-slate-200"
                        }`}
                      >
                        PATH (&quot;overmark&quot;)
                      </button>
                    </div>

                    <button
                      type="button"
                      onClick={handleCopySnippet}
                      className={`flex items-center gap-1.5 rounded-lg px-2.5 py-1 text-[11px] font-semibold transition ${
                        copied
                          ? "bg-emerald-500/20 text-emerald-300 ring-1 ring-emerald-400/40"
                          : "bg-amber-400 text-slate-950 hover:bg-amber-300"
                      }`}
                    >
                      {copied ? (
                        <>
                          <Check className="h-3.5 w-3.5" />
                          Copied!
                        </>
                      ) : (
                        <>
                          <Copy className="h-3.5 w-3.5" />
                          Copy JSON
                        </>
                      )}
                    </button>
                  </div>
                </div>

                <pre className="overflow-x-auto rounded-lg border border-white/8 bg-slate-950/90 p-3 font-mono text-[11px] leading-relaxed text-cyan-200 select-all">
                  {mcpConfigJson}
                </pre>

                <p className="text-[11px] leading-snug text-slate-400">
                  Paste this into your MCP client config. When your assistant
                  calls{" "}
                  <code className="font-mono text-slate-200">
                    capture_screen
                  </code>{" "}
                  or{" "}
                  <code className="font-mono text-slate-200">
                    draw_annotations
                  </code>
                  , Overmark starts its click-through overlay daemon
                  automatically if it is not already running.
                </p>
              </div>

              {/* Live Overlay Controls / Quick Test Card */}
              <div className="space-y-3 rounded-xl border border-white/10 bg-slate-900/60 p-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div>
                    <h3 className="text-xs font-semibold text-slate-200">
                      Live Overlay Controls &amp; Quick Test
                    </h3>
                    <p className="text-[11px] text-slate-400">
                      Preview Overmark&apos;s lightboard arrows and handwritten
                      KaTeX math right now.
                    </p>
                  </div>
                  <div className="flex items-center gap-2 text-[11px]">
                    <span className="rounded-full border border-white/10 bg-slate-950/80 px-2.5 py-0.5 font-medium text-slate-300">
                      Annotations:{" "}
                      <strong className="text-white">
                        {runtime?.annotation_count ?? 0}
                      </strong>
                    </span>
                    <span
                      className={`rounded-full border px-2.5 py-0.5 font-medium ${
                        runtime?.overlay_interactive
                          ? "border-cyan-400/40 bg-cyan-500/15 text-cyan-200"
                          : "border-emerald-400/30 bg-emerald-500/10 text-emerald-300"
                      }`}
                    >
                      {runtime?.overlay_interactive
                        ? "Interactive Lock"
                        : "Click-Through"}
                    </span>
                  </div>
                </div>

                {runtime?.status_message && (
                  <div className="rounded-lg border border-white/8 bg-slate-950/60 px-3 py-1.5 text-[11px] text-slate-300">
                    {runtime.status_message}
                  </div>
                )}

                <div className="grid grid-cols-2 gap-2">
                  <button
                    type="button"
                    onClick={() =>
                      runOverlayAction(() =>
                        api.loadDemoScene("ui_walkthrough")
                      )
                    }
                    className="flex items-center justify-center gap-1.5 rounded-lg border border-amber-400/25 bg-amber-400/10 px-3 py-2 text-xs font-medium text-amber-200 transition hover:bg-amber-400/20"
                  >
                    <Sparkles className="h-3.5 w-3.5" />
                    Demo: UI Arrows
                  </button>

                  <button
                    type="button"
                    onClick={() =>
                      runOverlayAction(() =>
                        api.loadDemoScene("pdf_math_derivation")
                      )
                    }
                    className="flex items-center justify-center gap-1.5 rounded-lg border border-violet-400/25 bg-violet-400/10 px-3 py-2 text-xs font-medium text-violet-200 transition hover:bg-violet-400/20"
                  >
                    <Sigma className="h-3.5 w-3.5" />
                    Demo: Math (KaTeX)
                  </button>

                  <button
                    type="button"
                    onClick={() =>
                      runOverlayAction(() =>
                        api.setOverlayInteractive(
                          !(runtime?.overlay_interactive ?? false)
                        )
                      )
                    }
                    className="flex items-center justify-center gap-1.5 rounded-lg border border-white/12 bg-white/5 px-3 py-2 text-xs font-medium text-slate-200 transition hover:bg-white/12"
                  >
                    <MousePointerClick className="h-3.5 w-3.5" />
                    Toggle Interactive
                  </button>

                  <button
                    type="button"
                    onClick={() =>
                      runOverlayAction(() => api.clearAnnotations())
                    }
                    className="flex items-center justify-center gap-1.5 rounded-lg border border-white/12 bg-white/5 px-3 py-2 text-xs font-medium text-slate-200 transition hover:border-rose-400/35 hover:bg-rose-500/15 hover:text-rose-200"
                  >
                    <Eraser className="h-3.5 w-3.5" />
                    Clear Overlay
                  </button>
                </div>
              </div>
            </section>
          )}

          {tab === "capture" && (
            <section className="space-y-4">
              <div>
                <h2 className="text-base font-semibold text-white">
                  Capture &amp; Privacy
                </h2>
                <p className="mt-0.5 text-xs text-slate-400">
                  Control how{" "}
                  <code className="font-mono text-slate-200">
                    capture_screen
                  </code>{" "}
                  prepares screenshots and which sensitive apps automatically
                  block capture.
                </p>
              </div>

              <label className="flex items-center justify-between gap-4 rounded-xl border border-white/10 bg-slate-900/60 px-4 py-3 text-xs">
                <div>
                  <div className="font-medium text-slate-200">
                    Exclude overlay from screenshots
                  </div>
                  <div className="mt-0.5 text-slate-400">
                    Prevents your AI client from seeing previous arrows and
                    notes in subsequent captures.
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={config.exclude_overlay_from_capture}
                  onChange={(e) =>
                    update("exclude_overlay_from_capture", e.target.checked)
                  }
                  className="h-4 w-4 shrink-0 accent-amber-400"
                />
              </label>

              <label className="flex items-center justify-between gap-4 rounded-xl border border-white/10 bg-slate-900/60 px-4 py-3 text-xs">
                <div>
                  <div className="font-medium text-slate-200">
                    Burn invisible 0..1000 coordinate grid into captures
                  </div>
                  <div className="mt-0.5 text-slate-400">
                    Adds subtle reference lines and interior (x,y) markers to
                    captured frames so vision models hit small controls
                    accurately (never visible on your screen).
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={config.send_coordinate_grid}
                  onChange={(e) =>
                    update("send_coordinate_grid", e.target.checked)
                  }
                  className="h-4 w-4 shrink-0 accent-amber-400"
                />
              </label>

              <label className="block space-y-2 rounded-xl border border-white/10 bg-slate-900/60 p-4 text-xs">
                <div className="font-medium text-slate-200">
                  Protected Apps (Screenshot Block)
                </div>
                <p className="text-slate-400">
                  Comma-separated app names or window classes. Whenever a
                  matching window is visible on an active workspace,{" "}
                  <code className="font-mono text-slate-200">
                    capture_screen
                  </code>{" "}
                  is blocked fail-closed.
                </p>
                {runtime && !runtime.platform.excluded_apps_supported && (
                  <div className="rounded-lg border border-amber-400/25 bg-amber-950/25 px-3 py-2 text-[11px] leading-snug text-amber-200/90">
                    Active protected-app blocking is currently enforced on
                    Hyprland and Sway and is not yet active on this platform (
                    {runtime.platform.os} · {runtime.platform.display_server}).
                    Your list is still saved for future support.
                  </div>
                )}
                <input
                  type="text"
                  value={excludedAppsInput}
                  onChange={(e) => {
                    const raw = e.target.value;
                    setExcludedAppsInput(raw);
                    update(
                      "excluded_apps",
                      raw
                        .split(",")
                        .map((item) => item.trim())
                        .filter((item) => item.length > 0)
                    );
                  }}
                  placeholder="1Password, Bitwarden, KeePassXC"
                  className="w-full rounded-lg border border-white/15 bg-slate-950/90 px-3 py-2 text-xs text-white placeholder-slate-500 outline-none focus:border-amber-400"
                />
              </label>
            </section>
          )}

          {tab === "shortcuts" && (
            <section className="space-y-4">
              <div>
                <h2 className="text-base font-semibold text-white">
                  Shortcuts &amp; System
                </h2>
                <p className="mt-0.5 text-xs text-slate-400">
                  Instant keyboard controls for clearing or interacting with the
                  overlay, plus detected platform capabilities.
                </p>
              </div>

              <div className="space-y-2.5 rounded-xl border border-white/10 bg-slate-900/60 p-4 text-xs">
                <div className="text-[11px] font-semibold tracking-wide uppercase text-slate-400">
                  Global Shortcuts
                </div>
                <div className="flex items-center justify-between">
                  <span className="text-slate-200">Clear Screen Overlay</span>
                  <kbd className="rounded bg-white/10 px-2 py-0.5 font-mono text-[11px] text-amber-300">
                    {formatShortcut(config.shortcut_clear_overlay)}
                  </kbd>
                </div>
                <div className="flex items-center justify-between">
                  <span className="text-slate-200">
                    Toggle Card Interaction
                  </span>
                  <kbd className="rounded bg-white/10 px-2 py-0.5 font-mono text-[11px] text-amber-300">
                    {formatShortcut(config.shortcut_toggle_interact)}
                  </kbd>
                </div>
              </div>

              {isWayland && (
                <div className="space-y-2 rounded-xl border border-cyan-400/20 bg-cyan-950/20 p-4 text-[11px] text-slate-300">
                  <div className="font-semibold text-cyan-200">
                    Wayland Compositor Keybindings (Hyprland / Sway / Omarchy)
                  </div>
                  <p className="leading-relaxed text-slate-400">
                    Wayland compositors manage global hotkeys directly. Bind
                    your preferred shortcuts to Overmark&apos;s instant CLI:
                  </p>
                  <pre className="overflow-x-auto rounded-lg bg-slate-950/80 p-2.5 font-mono text-[10.5px] text-cyan-200">
{`overmark --clear
overmark --toggle-interact
overmark --settings`}
                  </pre>
                </div>
              )}

              {runtime && (
                <div className="space-y-2 rounded-xl border border-white/10 bg-slate-900/60 p-4 text-xs">
                  <div className="text-[11px] font-semibold tracking-wide uppercase text-slate-400">
                    Platform Capabilities
                  </div>
                  <div className="grid grid-cols-2 gap-y-1.5 text-[11px]">
                    <span className="text-slate-400">Operating System</span>
                    <span className="font-mono text-slate-200">
                      {runtime.platform.os}
                    </span>

                    <span className="text-slate-400">Display Server</span>
                    <span className="font-mono text-slate-200">
                      {runtime.platform.display_server}
                    </span>

                    <span className="text-slate-400">Click-Through Overlay</span>
                    <span className="text-slate-200">
                      {runtime.platform.click_through_supported
                        ? "Supported"
                        : "Limited"}
                    </span>

                    <span className="text-slate-400">
                      Capture Self-Exclusion
                    </span>
                    <span className="text-slate-200">
                      {runtime.platform.capture_self_exclusion_supported
                        ? "Supported"
                        : "Fallback"}
                    </span>

                    <span className="text-slate-400">
                      Protected Apps Block
                    </span>
                    <span className="text-slate-200">
                      {runtime.platform.excluded_apps_supported
                        ? "Active (Hyprland / Sway)"
                        : "Not enforced on this platform"}
                    </span>
                  </div>

                  {runtime.platform.notes && (
                    <p className="mt-2 rounded-lg border border-white/8 bg-slate-950/60 px-3 py-2 text-[11px] leading-snug text-slate-300">
                      {runtime.platform.notes}
                    </p>
                  )}
                </div>
              )}
            </section>
          )}
        </div>

        {/* Footer */}
        <footer className="flex items-center justify-between border-t border-white/10 bg-slate-900/40 px-6 py-3">
          <div className="text-xs">
            {error && <span className="text-rose-400">{error}</span>}
            {!error && savedBanner && (
              <span className="flex items-center gap-1.5 text-emerald-400">
                <Check className="h-3.5 w-3.5" /> Settings saved
              </span>
            )}
            {!error && !savedBanner && isDirty && (
              <span className="text-amber-300/90">Unsaved changes</span>
            )}
          </div>
          <button
            type="button"
            onClick={handleSave}
            className="flex items-center gap-1.5 rounded-lg bg-amber-400 px-3.5 py-1.5 text-xs font-semibold text-slate-950 transition hover:bg-amber-300"
          >
            <Save className="h-3.5 w-3.5" />
            Save Changes
          </button>
        </footer>
      </main>
    </div>
  );
}
