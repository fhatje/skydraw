import "@/styles/global.css";

import {
  Bot,
  Check,
  Eye,
  Keyboard,
  Mic,
  RefreshCw,
  Save,
  ShieldCheck,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { api, onStatusUpdate } from "@/lib/ipc";
import type {
  AppConfig,
  AppRuntimeState,
  LocalModelInfo,
} from "@/schema/annotations";

type TabId = "model" | "voice" | "capture" | "appearance";

export function SettingsApp() {
  const [tab, setTab] = useState<TabId>("model");
  const [config, setConfig] = useState<AppConfig | null>(null);
  const [excludedAppsInput, setExcludedAppsInput] = useState("");
  const [runtime, setRuntime] = useState<AppRuntimeState | null>(null);
  const [localModels, setLocalModels] = useState<LocalModelInfo[]>([]);
  const [scanning, setScanning] = useState(false);
  const [savedBanner, setSavedBanner] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const dirtyRef = useRef(false);
  const configRef = useRef<AppConfig | null>(null);

  const scanLocal = () => {
    setScanning(true);
    api
      .discoverLocalModels()
      .then((models) => setLocalModels(models))
      .catch(() => {})
      .finally(() => setScanning(false));
  };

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
            configRef.current = cfg;
            setConfig(cfg);
            setExcludedAppsInput(cfg.excluded_apps.join(", "));
            if (forceConfig) dirtyRef.current = false;
          })
          .catch((e) => {
            if (active && forceConfig) setError(String(e));
          });
      }
    };

    loadFromBackend(true);
    scanLocal();

    const onWindowFocus = () => {
      loadFromBackend(false);
    };
    window.addEventListener("focus", onWindowFocus);

    const unlistenPromise = onStatusUpdate((next) => {
      if (!active) return;
      setRuntime(next);
      if (!dirtyRef.current) {
        const cur = configRef.current;
        if (
          !cur ||
          cur.llm_provider !== next.configured_provider ||
          cur.llm_model !== next.configured_model
        ) {
          api
            .getConfig()
            .then((cfg) => {
              if (!active || dirtyRef.current) return;
              configRef.current = cfg;
              setConfig(cfg);
              setExcludedAppsInput(cfg.excluded_apps.join(", "));
            })
            .catch(() => {});
        }
      }
    });

    return () => {
      active = false;
      window.removeEventListener("focus", onWindowFocus);
      unlistenPromise.then((fn) => fn()).catch(() => {});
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
    setConfig((prev) => {
      if (!prev) return prev;
      const next = { ...prev, [key]: value };
      configRef.current = next;
      return next;
    });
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
      configRef.current = updated;
      setConfig(updated);
      setExcludedAppsInput(updated.excluded_apps.join(", "));
      setSavedBanner(true);
      window.setTimeout(() => setSavedBanner(false), 1800);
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
    icon: typeof Bot;
    badge?: string;
  }> = [
    { id: "model", label: "Model & Auth", icon: Bot },
    { id: "voice", label: "Voice / STT", icon: Mic, badge: "Bald" },
    { id: "capture", label: "Capture & Privacy", icon: Eye },
    { id: "appearance", label: "Style & Shortcuts", icon: Keyboard },
  ];

  return (
    <div className="flex h-screen bg-slate-950 text-slate-100">
      {/* Sidebar */}
      <aside className="flex w-52 flex-col border-r border-white/10 bg-slate-900/50 p-3">
        <div className="mb-4 px-2 pt-1">
          <h1 className="text-sm font-bold tracking-tight text-white">
            Overmark
          </h1>
          <p className="text-[11px] text-slate-400">MIT Open Source · v0.1.0</p>
        </div>

        <nav className="flex-1 space-y-1">
          {navItems.map(({ id, label, icon: Icon, badge }) => (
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
              {badge && (
                <span className="rounded bg-white/8 px-1.5 py-0.5 text-[9px] font-semibold tracking-wide uppercase text-slate-400">
                  {badge}
                </span>
              )}
            </button>
          ))}
        </nav>

        {runtime && (
          <div className="mt-3 rounded-lg border border-white/10 bg-slate-950/70 p-2.5 text-[11px] text-slate-400">
            <div className="flex items-center gap-1.5 font-medium text-slate-200">
              <ShieldCheck className="h-3.5 w-3.5 shrink-0 text-emerald-400" />
              <span className="truncate">
                {runtime.platform.os} · {runtime.platform.display_server}
              </span>
            </div>
            <p className="mt-1 leading-snug">
              Click-through:{" "}
              {runtime.platform.click_through_supported ? "Active" : "Limited"}
            </p>
            <p className="leading-snug">
              Self-exclusion:{" "}
              {runtime.platform.capture_self_exclusion_supported
                ? "Active"
                : "Fallback"}
            </p>
            <p className="leading-snug">
              Excluded apps:{" "}
              {runtime.platform.excluded_apps_supported
                ? "Active"
                : "Not active"}
            </p>
          </div>
        )}
      </aside>

      {/* Main content */}
      <main className="flex flex-1 flex-col overflow-hidden">
        <div className="flex-1 space-y-5 overflow-y-auto p-6">
          {tab === "model" && (
            <section className="space-y-4">
              <div>
                <h2 className="text-base font-semibold text-white">
                  Vision Model & Authentication
                </h2>
                <p className="mt-0.5 text-xs text-slate-400">
                  Zero-setup default auto-detects your logged-in Codex CLI or
                  running local Ollama / LM Studio vision models.
                </p>
              </div>

              {/* Zero-setup local & CLI model discovery */}
              <div className="rounded-xl border border-white/10 bg-slate-900/60 p-3.5">
                <div className="flex items-center justify-between">
                  <span className="text-xs font-semibold text-slate-200">
                    Detected Local &amp; CLI Backends (Zero Setup)
                  </span>
                  <button
                    type="button"
                    onClick={scanLocal}
                    disabled={scanning}
                    className="flex items-center gap-1 rounded-md bg-white/8 px-2 py-1 text-[11px] text-slate-200 transition hover:bg-white/15 disabled:opacity-50"
                  >
                    <RefreshCw
                      className={`h-3 w-3 ${scanning ? "animate-spin" : ""}`}
                    />
                    Refresh
                  </button>
                </div>

                {localModels.length === 0 ? (
                  <p className="mt-2 text-[11px] text-slate-400">
                    {scanning
                      ? "Scanning Ollama (11434) and LM Studio (1234)..."
                      : "No local models detected. Start Ollama or LM Studio to run locally with zero setup."}
                  </p>
                ) : (
                  <div className="mt-2.5 flex flex-wrap gap-1.5">
                    <button
                      type="button"
                      onClick={() => {
                        const preferred =
                          localModels.find((m) => m.provider === "codex_cli") ??
                          localModels[0];
                        const provider = preferred?.provider ?? "ollama";
                        update("llm_provider", provider);
                        update("llm_auth", "local_no_auth");
                        update("llm_model", "auto");
                        update(
                          "llm_base_url",
                          provider === "codex_cli"
                            ? null
                            : (preferred?.base_url ?? "http://127.0.0.1:11434")
                        );
                      }}
                      className={`rounded-lg border px-2.5 py-1 text-[11px] font-medium transition ${
                        config.llm_model === "auto"
                          ? "border-amber-400/60 bg-amber-400/15 text-amber-200"
                          : "border-white/10 bg-slate-950/60 text-slate-300 hover:border-white/25"
                      }`}
                    >
                      Auto (best local vision)
                    </button>
                    {localModels.map((m) => {
                      const active =
                        config.llm_provider === m.provider &&
                        config.llm_model === m.name;
                      return (
                        <button
                          key={`${m.provider}-${m.name}`}
                          type="button"
                          onClick={() => {
                            update("llm_provider", m.provider);
                            update("llm_auth", "local_no_auth");
                            update("llm_model", m.name);
                            update(
                              "llm_base_url",
                              m.provider === "codex_cli" ? null : m.base_url
                            );
                          }}
                          title={m.description ?? m.name}
                          className={`flex items-center gap-1.5 rounded-lg border px-2.5 py-1 text-[11px] transition ${
                            active
                              ? "border-amber-400/60 bg-amber-400/15 text-amber-200"
                              : "border-white/10 bg-slate-950/60 text-slate-300 hover:border-white/25"
                          }`}
                        >
                          <span className="font-mono">
                            {m.display_name || m.name}
                          </span>
                          {m.provider === "codex_cli" && (
                            <span className="rounded bg-cyan-500/20 px-1 py-0.2 text-[9px] font-bold uppercase text-cyan-300">
                              Codex
                            </span>
                          )}
                          {m.supports_vision && (
                            <span className="rounded bg-emerald-500/20 px-1 py-0.2 text-[9px] font-bold uppercase text-emerald-300">
                              Vision
                            </span>
                          )}
                        </button>
                      );
                    })}
                  </div>
                )}
              </div>

              <div className="grid grid-cols-2 gap-4">
                <label className="block space-y-1.5 text-xs">
                  <span className="font-medium text-slate-300">Provider</span>
                  <select
                    value={config.llm_provider}
                    onChange={(e) =>
                      update(
                        "llm_provider",
                        e.target.value as AppConfig["llm_provider"]
                      )
                    }
                    className="w-full rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-white outline-none focus:border-amber-400"
                  >
                    <option value="codex_cli">
                      Codex CLI (Logged-in · Fast)
                    </option>
                    <option value="ollama">Ollama (Local)</option>
                    <option value="open_ai_compatible">
                      OpenAI-Compatible (LM Studio / Local)
                    </option>
                    <option value="gemini" disabled>
                      Google Gemini (In Vorbereitung)
                    </option>
                    <option value="open_ai" disabled>
                      OpenAI (In Vorbereitung)
                    </option>
                    <option value="anthropic" disabled>
                      Anthropic Claude (In Vorbereitung)
                    </option>
                  </select>
                </label>

                <label className="block space-y-1.5 text-xs">
                  <span className="font-medium text-slate-300">Auth Method</span>
                  <select
                    value={config.llm_auth}
                    onChange={(e) =>
                      update(
                        "llm_auth",
                        e.target.value as AppConfig["llm_auth"]
                      )
                    }
                    className="w-full rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-white outline-none focus:border-amber-400"
                  >
                    <option value="local_no_auth">
                      Local / Codex CLI (Aktiv)
                    </option>
                    <option value="api_key" disabled>
                      BYOK API Key (In Vorbereitung)
                    </option>
                    <option value="o_auth_device_code" disabled>
                      OAuth Device Login (In Vorbereitung)
                    </option>
                    <option value="o_auth_pkce" disabled>
                      OAuth PKCE Login (In Vorbereitung)
                    </option>
                  </select>
                </label>
              </div>

              <div className="grid grid-cols-2 gap-4">
                <label className="block space-y-1.5 text-xs">
                  <span className="font-medium text-slate-300">Model ID</span>
                  <input
                    type="text"
                    value={config.llm_model}
                    onChange={(e) => update("llm_model", e.target.value)}
                    className="w-full rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-white outline-none focus:border-amber-400"
                  />
                </label>

                <label className="block space-y-1.5 text-xs">
                  <span className="font-medium text-slate-300">
                    Speed vs. Precision
                  </span>
                  <select
                    value={config.vision_speed}
                    onChange={(e) =>
                      update(
                        "vision_speed",
                        e.target.value as AppConfig["vision_speed"]
                      )
                    }
                    className="w-full rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-white outline-none focus:border-amber-400"
                  >
                    <option value="fast">
                      Fast (no thinking · 1280px · snappiest)
                    </option>
                    <option value="accurate">
                      Accurate (light thinking · 1600px · tiny UIs)
                    </option>
                  </select>
                </label>
              </div>

              <label className="block space-y-1.5 text-xs">
                <span className="font-medium text-slate-300">
                  Custom Base URL (optional, e.g. http://localhost:11434/v1)
                </span>
                <input
                  type="text"
                  value={config.llm_base_url ?? ""}
                  onChange={(e) =>
                    update(
                      "llm_base_url",
                      e.target.value.trim() ? e.target.value.trim() : null
                    )
                  }
                  placeholder="Default provider endpoint"
                  className="w-full rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-white placeholder-slate-500 outline-none focus:border-amber-400"
                />
              </label>
            </section>
          )}

          {tab === "voice" && (
            <section className="space-y-4">
              <div className="flex items-start justify-between gap-3">
                <div>
                  <h2 className="text-base font-semibold text-white">
                    Modular Dictation (STT)
                  </h2>
                  <p className="mt-0.5 text-xs text-slate-400">
                    Spracheingabe per lokalem Whisper, Cloud-STT oder direktem
                    Audio-to-LLM.
                  </p>
                </div>
                <span className="shrink-0 rounded-md border border-amber-400/35 bg-amber-400/15 px-2 py-0.5 text-[10px] font-semibold tracking-wide uppercase text-amber-200">
                  In Vorbereitung
                </span>
              </div>

              <div className="rounded-xl border border-amber-400/20 bg-amber-950/20 px-3.5 py-2.5 text-xs text-amber-200/90">
                Diktieren ist in dieser Version noch nicht verdrahtet. Alle
                Voice-/STT-Optionen unten sind vorübergehend deaktiviert.
              </div>

              <div className="space-y-4 opacity-55">
                <label className="block space-y-1.5 text-xs">
                  <span className="font-medium text-slate-300">
                    STT Backend
                  </span>
                  <select
                    disabled
                    value={config.stt_backend}
                    onChange={(e) =>
                      update(
                        "stt_backend",
                        e.target.value as AppConfig["stt_backend"]
                      )
                    }
                    className="w-full cursor-not-allowed rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-slate-400 outline-none"
                  >
                    <option value="local_whisper">
                      Local Whisper (whisper.cpp · In Vorbereitung)
                    </option>
                    <option value="cloud_open_ai_compatible">
                      Cloud STT (In Vorbereitung)
                    </option>
                    <option value="direct_multimodal_audio">
                      Direct Audio to Multimodal LLM (In Vorbereitung)
                    </option>
                  </select>
                </label>

                <div className="grid grid-cols-2 gap-4">
                  <label className="block space-y-1.5 text-xs">
                    <span className="font-medium text-slate-300">
                      Whisper Model
                    </span>
                    <select
                      disabled
                      value={config.whisper_model}
                      onChange={(e) => update("whisper_model", e.target.value)}
                      className="w-full cursor-not-allowed rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-slate-400 outline-none"
                    >
                      <option value="tiny">tiny (~75 MB · fastest)</option>
                      <option value="base">base (~145 MB · balanced)</option>
                      <option value="small">small (~465 MB · accurate)</option>
                      <option value="large-v3-turbo">
                        large-v3-turbo (~1.6 GB · best)
                      </option>
                    </select>
                  </label>

                  <label className="block space-y-1.5 text-xs">
                    <span className="font-medium text-slate-300">Language</span>
                    <input
                      disabled
                      type="text"
                      value={config.stt_language}
                      onChange={(e) => update("stt_language", e.target.value)}
                      placeholder="auto, de, en"
                      className="w-full cursor-not-allowed rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-slate-400 outline-none"
                    />
                  </label>
                </div>
              </div>
            </section>
          )}

          {tab === "capture" && (
            <section className="space-y-4">
              <div>
                <h2 className="text-base font-semibold text-white">
                  Screen Capture & Privacy
                </h2>
                <p className="mt-0.5 text-xs text-slate-400">
                  Control when frames are captured and which sensitive apps are
                  automatically excluded.
                </p>
              </div>

              <div className="grid grid-cols-2 gap-4">
                <label className="block space-y-1.5 text-xs">
                  <span className="font-medium text-slate-300">
                    Default Capture Mode
                  </span>
                  <select
                    value={config.default_capture_mode}
                    onChange={(e) =>
                      update(
                        "default_capture_mode",
                        e.target.value as AppConfig["default_capture_mode"]
                      )
                    }
                    className="w-full rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-white outline-none focus:border-amber-400"
                  >
                    <option value="ask">Ask (On-Demand)</option>
                    <option value="guide">Guide (Step-by-Step)</option>
                    <option value="watch" disabled>
                      Watch (In Vorbereitung)
                    </option>
                  </select>
                </label>

                <label className="block space-y-1.5 text-xs">
                  <span className="font-medium text-slate-300">
                    Guide Poll Interval (ms)
                  </span>
                  <input
                    type="number"
                    min={500}
                    max={3000}
                    step={100}
                    value={config.watch_interval_ms}
                    onChange={(e) =>
                      update("watch_interval_ms", Number(e.target.value) || 900)
                    }
                    className="w-full rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-white outline-none focus:border-amber-400"
                  />
                </label>
              </div>

              <label className="block space-y-1.5 rounded-xl border border-white/10 bg-slate-900/60 p-3.5 text-xs">
                <div className="font-medium text-slate-200">
                  Geschützte Apps (kommagetrennt · Screenshot-Sperre)
                </div>
                <p className="text-slate-400">
                  Sobald ein Fenster mit passender Klasse oder Titel auf dem
                  aktiven Workspace sichtbar ist, werden Screenshots und
                  Guide-Auto-Advance sofort blockiert.
                </p>
                {runtime && !runtime.platform.excluded_apps_supported && (
                  <div className="rounded-lg border border-amber-400/25 bg-amber-950/25 px-3 py-2 text-[11px] leading-snug text-amber-200/90">
                    Hinweis: Aktive Fensterlisten-Blockierung wird aktuell auf
                    Hyprland und Sway durchgesetzt und ist auf diesem System (
                    {runtime.platform.os} · {runtime.platform.display_server})
                    noch nicht aktiv. Die Liste wird dennoch gespeichert.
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
                  className="mt-1 w-full rounded-lg border border-white/15 bg-slate-950/90 px-3 py-2 text-xs text-white placeholder-slate-500 outline-none focus:border-amber-400"
                />
              </label>

              <label className="flex items-center justify-between rounded-xl border border-white/10 bg-slate-900/60 px-3.5 py-2.5 text-xs">
                <div>
                  <div className="font-medium text-slate-200">
                    Exclude overlay from screenshots
                  </div>
                  <div className="text-slate-400">
                    Prevents the model from seeing its own arrows in subsequent
                    captures.
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={config.exclude_overlay_from_capture}
                  onChange={(e) =>
                    update("exclude_overlay_from_capture", e.target.checked)
                  }
                  className="h-4 w-4 accent-amber-400"
                />
              </label>

              <label className="flex items-center justify-between rounded-xl border border-white/10 bg-slate-900/60 px-3.5 py-2.5 text-xs">
                <div>
                  <div className="font-medium text-slate-200">
                    Burn invisible coordinate grid into captures
                  </div>
                  <div className="text-slate-400">
                    Helps weaker vision models hit tiny checkboxes accurately
                    (hidden from your screen).
                  </div>
                </div>
                <input
                  type="checkbox"
                  checked={config.send_coordinate_grid}
                  onChange={(e) =>
                    update("send_coordinate_grid", e.target.checked)
                  }
                  className="h-4 w-4 accent-amber-400"
                />
              </label>
            </section>
          )}

          {tab === "appearance" && (
            <section className="space-y-4">
              <div>
                <h2 className="text-base font-semibold text-white">
                  Annotation Style & Global Shortcuts
                </h2>
                <p className="mt-0.5 text-xs text-slate-400">
                  Tune marker appearance and keyboard shortcuts.
                </p>
              </div>

              <div className="grid grid-cols-2 gap-4 opacity-60">
                <label className="block space-y-1.5 text-xs">
                  <span className="flex items-center justify-between font-medium text-slate-300">
                    <span>Marker Style</span>
                    <span className="rounded bg-white/8 px-1.5 py-0.5 text-[9px] font-semibold uppercase text-slate-400">
                      In Vorbereitung
                    </span>
                  </span>
                  <select
                    disabled
                    value={config.marker_style}
                    onChange={(e) =>
                      update(
                        "marker_style",
                        e.target.value as AppConfig["marker_style"]
                      )
                    }
                    className="w-full cursor-not-allowed rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-slate-400 outline-none"
                  >
                    <option value="hand_drawn">
                      Hand-Drawn Teacher Marker
                    </option>
                    <option value="crisp_vector">Crisp Technical Vector</option>
                  </select>
                </label>

                <label className="block space-y-1.5 text-xs">
                  <span className="flex items-center justify-between font-medium text-slate-300">
                    <span>Font Scale</span>
                    <span className="rounded bg-white/8 px-1.5 py-0.5 text-[9px] font-semibold uppercase text-slate-400">
                      In Vorbereitung
                    </span>
                  </span>
                  <input
                    disabled
                    type="number"
                    min={0.8}
                    max={1.5}
                    step={0.1}
                    value={config.font_scale}
                    onChange={(e) =>
                      update("font_scale", Number(e.target.value) || 1.0)
                    }
                    className="w-full cursor-not-allowed rounded-lg border border-white/15 bg-slate-900 px-3 py-2 text-xs text-slate-400 outline-none"
                  />
                </label>
              </div>

              <div className="space-y-2 rounded-xl border border-white/10 bg-slate-900/50 p-3.5 text-xs">
                <div className="flex items-center justify-between">
                  <span className="text-slate-300">Toggle Prompt Bar</span>
                  <kbd className="rounded bg-white/10 px-2 py-0.5 font-mono text-[11px] text-amber-300">
                    {formatShortcut(config.shortcut_toggle_bar)}
                  </kbd>
                </div>
                <div className="flex items-center justify-between">
                  <span className="text-slate-300">Clear Screen Overlay</span>
                  <kbd className="rounded bg-white/10 px-2 py-0.5 font-mono text-[11px] text-amber-300">
                    {formatShortcut(config.shortcut_clear_overlay)}
                  </kbd>
                </div>
                <div className="flex items-center justify-between">
                  <span className="text-slate-300">
                    Toggle Card Interaction
                  </span>
                  <kbd className="rounded bg-white/10 px-2 py-0.5 font-mono text-[11px] text-amber-300">
                    {formatShortcut(config.shortcut_toggle_interact)}
                  </kbd>
                </div>
              </div>

              {isWayland && (
                <div className="space-y-2 rounded-xl border border-cyan-400/20 bg-cyan-950/20 p-3.5 text-[11px] text-slate-300">
                  <div className="font-semibold text-cyan-200">
                    Wayland Compositor Keybindings (Hyprland / Sway / Omarchy)
                  </div>
                  <p className="leading-relaxed text-slate-400">
                    Wayland compositors manage global hotkeys directly. Bind
                    your preferred shortcuts to Overmark&apos;s instant
                    socket CLI:
                  </p>
                  <pre className="overflow-x-auto rounded-lg bg-slate-950/80 p-2.5 font-mono text-[10.5px] text-cyan-200">
{`overmark --toggle-bar
overmark --clear
overmark --toggle-interact`}
                  </pre>
                </div>
              )}
            </section>
          )}
        </div>

        {/* Footer */}
        <footer className="flex items-center justify-between border-t border-white/10 bg-slate-900/40 px-6 py-3">
          <div className="text-xs">
            {error && <span className="text-rose-400">{error}</span>}
            {savedBanner && (
              <span className="flex items-center gap-1.5 text-emerald-400">
                <Check className="h-3.5 w-3.5" /> Settings saved
              </span>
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
