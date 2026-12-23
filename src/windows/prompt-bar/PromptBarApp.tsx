import "@/styles/global.css";

import {
  AlertCircle,
  ChevronDown,
  Eraser,
  GripVertical,
  Loader2,
  Mic,
  MousePointerClick,
  Pause,
  Play,
  Power,
  Send,
  Settings,
  Sparkles,
  Square,
  StepForward,
  X,
} from "lucide-react";
import {
  type FormEvent,
  type KeyboardEvent as ReactKeyboardEvent,
  type PointerEvent as ReactPointerEvent,
  useEffect,
  useRef,
  useState,
} from "react";

import { api, onStatusUpdate } from "@/lib/ipc";
import type {
  AppRuntimeState,
  CaptureMode,
  DemoScene,
  LocalModelInfo,
} from "@/schema/annotations";

const MODE_LABELS: Record<CaptureMode, string> = {
  ask: "Ask",
  watch: "Watch",
  guide: "Guide",
};

const MAX_PROMPT_HISTORY = 20;

export function PromptBarApp() {
  const [prompt, setPrompt] = useState("");
  const [runtime, setRuntime] = useState<AppRuntimeState | null>(null);
  const [models, setModels] = useState<LocalModelInfo[]>([]);
  const [demoIndex, setDemoIndex] = useState(0);
  const [micHint, setMicHint] = useState(false);
  const [promptHistory, setPromptHistory] = useState<string[]>([]);
  const [historyIndex, setHistoryIndex] = useState(-1);
  const draftPromptRef = useRef("");
  const inputRef = useRef<HTMLInputElement | null>(null);
  const layerDragOriginRef = useRef<{ x: number; y: number } | null>(null);
  const pendingNudgeRef = useRef<{ dx: number; dy: number }>({ dx: 0, dy: 0 });
  const nudgeRafRef = useRef<number | null>(null);
  const nudgeInFlightRef = useRef(false);
  const lastModelScanRef = useRef(0);

  const focusInputNow = () => {
    const el = inputRef.current;
    if (!el || el.disabled) return;
    el.focus({ preventScroll: true });
    window.requestAnimationFrame(() => {
      if (inputRef.current && !inputRef.current.disabled) {
        inputRef.current.focus({ preventScroll: true });
      }
    });
  };

  useEffect(() => {
    let active = true;

    const refreshModels = (force: boolean) => {
      const now = Date.now();
      if (!force && now - lastModelScanRef.current < 5000) return;
      lastModelScanRef.current = now;
      api
        .discoverLocalModels()
        .then((list) => {
          if (active) setModels(list);
        })
        .catch(() => {});
    };

    api
      .getRuntimeState()
      .then((state) => {
        if (active) setRuntime(state);
      })
      .catch(() => {});

    refreshModels(true);

    const unlistenPromise = onStatusUpdate((next) => {
      if (active) setRuntime(next);
    });

    const onWindowFocus = () => {
      focusInputNow();
      refreshModels(false);
    };
    window.addEventListener("focus", onWindowFocus);
    // Focus immediately on initial mount if the bar starts focused
    focusInputNow();

    return () => {
      active = false;
      window.removeEventListener("focus", onWindowFocus);
      if (nudgeRafRef.current !== null) {
        window.cancelAnimationFrame(nudgeRafRef.current);
        nudgeRafRef.current = null;
      }
      unlistenPromise.then((fn) => fn()).catch(() => {});
    };
  }, []);

  const currentMode: CaptureMode = runtime?.capture_mode ?? "ask";
  const captureActive = runtime?.capture_active ?? false;
  const busy = runtime?.busy ?? false;
  const interactive = runtime?.overlay_interactive ?? false;
  const annotationCount = runtime?.annotation_count ?? 0;
  const statusMessage = runtime?.status_message ?? null;
  const lastError = runtime?.last_error ?? null;
  const activeModel = runtime?.active_model ?? null;
  const session = runtime?.session ?? {
    memory_turns: 0,
    guide_active: false,
    guide_paused: false,
    guide_goal: null,
    guide_step: 0,
    guide_instruction: null,
    guide_done: false,
  };
  const isGuide = currentMode === "guide";
  const isMac = runtime?.platform.os === "macos";

  useEffect(() => {
    if (!busy && document.hasFocus()) {
      focusInputNow();
    }
  }, [busy]);

  useEffect(() => {
    const onGlobalKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && busy) {
        e.preventDefault();
        void api.cancelPrompt().catch(() => {});
      }
    };
    window.addEventListener("keydown", onGlobalKeyDown);
    return () => window.removeEventListener("keydown", onGlobalKeyDown);
  }, [busy]);
  const isLayerShell = Boolean(
    runtime?.platform.display_server.includes("layer-shell")
  );
  const modKey = isMac ? "Cmd" : "Ctrl";

  const flushPendingNudge = () => {
    nudgeRafRef.current = null;
    if (nudgeInFlightRef.current || !layerDragOriginRef.current) return;
    const { dx, dy } = pendingNudgeRef.current;
    if (dx === 0 && dy === 0) return;
    pendingNudgeRef.current = { dx: 0, dy: 0 };
    nudgeInFlightRef.current = true;
    api
      .nudgePromptBar(dx, dy)
      .catch(() => {})
      .finally(() => {
        nudgeInFlightRef.current = false;
        if (
          layerDragOriginRef.current &&
          (pendingNudgeRef.current.dx !== 0 || pendingNudgeRef.current.dy !== 0)
        ) {
          scheduleNudgeFlush();
        }
      });
  };

  const scheduleNudgeFlush = () => {
    if (nudgeRafRef.current !== null || nudgeInFlightRef.current) return;
    nudgeRafRef.current = window.requestAnimationFrame(flushPendingNudge);
  };

  const handleGripPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!isLayerShell || e.button !== 0) return;
    e.preventDefault();
    e.currentTarget.setPointerCapture(e.pointerId);
    layerDragOriginRef.current = { x: e.clientX, y: e.clientY };
    pendingNudgeRef.current = { dx: 0, dy: 0 };
  };

  const handleGripPointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    const origin = layerDragOriginRef.current;
    if (!origin) return;
    const dx = Math.round(e.clientX - origin.x);
    const dy = Math.round(e.clientY - origin.y);
    if (Math.abs(dx) >= 1 || Math.abs(dy) >= 1) {
      pendingNudgeRef.current = { dx, dy };
      scheduleNudgeFlush();
    }
  };

  const handleGripPointerEnd = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (!layerDragOriginRef.current) return;
    layerDragOriginRef.current = null;
    pendingNudgeRef.current = { dx: 0, dy: 0 };
    if (nudgeRafRef.current !== null) {
      window.cancelAnimationFrame(nudgeRafRef.current);
      nudgeRafRef.current = null;
    }
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
  };

  const handleSubmit = async (e: FormEvent) => {
    e.preventDefault();
    if (busy) return;
    const text = prompt.trim();
    if (!text) {
      if (isGuide && session.guide_active) {
        await api.advanceGuideStep().catch(() => {});
      }
      return;
    }
    setPromptHistory((prev) => {
      const next = prev[prev.length - 1] === text ? prev : [...prev, text];
      return next.slice(-MAX_PROMPT_HISTORY);
    });
    setHistoryIndex(-1);
    draftPromptRef.current = "";
    setPrompt("");
    await api.submitPrompt(text).catch(() => {});
  };

  const handleCancel = async () => {
    const updated = await api.cancelPrompt().catch(() => null);
    if (updated) setRuntime(updated);
  };

  const handleInputKeyDown = (e: ReactKeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Escape") {
      if (busy) {
        e.preventDefault();
        void handleCancel();
      } else {
        void handleClear();
      }
      return;
    }

    if (e.key === "ArrowUp") {
      if (promptHistory.length === 0) return;
      e.preventDefault();
      if (historyIndex === -1) {
        draftPromptRef.current = prompt;
        const lastIdx = promptHistory.length - 1;
        setHistoryIndex(lastIdx);
        setPrompt(promptHistory[lastIdx] ?? "");
      } else if (historyIndex > 0) {
        const nextIdx = historyIndex - 1;
        setHistoryIndex(nextIdx);
        setPrompt(promptHistory[nextIdx] ?? "");
      }
      return;
    }

    if (e.key === "ArrowDown") {
      if (historyIndex === -1) return;
      e.preventDefault();
      if (historyIndex < promptHistory.length - 1) {
        const nextIdx = historyIndex + 1;
        setHistoryIndex(nextIdx);
        setPrompt(promptHistory[nextIdx] ?? "");
      } else {
        setHistoryIndex(-1);
        setPrompt(draftPromptRef.current);
      }
    }
  };

  const handleSelectMode = async (next: CaptureMode) => {
    if (next === currentMode) return;
    const updated = await api.setCaptureMode(next).catch(() => null);
    if (updated) setRuntime(updated);
  };

  const handleAdvanceGuide = async () => {
    if (busy || !session.guide_active) return;
    await api.advanceGuideStep().catch(() => {});
  };

  const handleToggleGuidePause = async () => {
    if (!session.guide_active) return;
    const updated = await api.toggleGuidePause().catch(() => null);
    if (updated) setRuntime(updated);
  };

  const handleStopGuide = async () => {
    if (!session.guide_active) return;
    const updated = await api.stopGuide().catch(() => null);
    if (updated) setRuntime(updated);
  };

  const handleRunDemo = async () => {
    const scenes: DemoScene[] = ["ui_walkthrough", "pdf_math_derivation"];
    const scene = scenes[demoIndex % scenes.length] ?? "ui_walkthrough";
    setDemoIndex((prev) => prev + 1);
    await api.loadDemoScene(scene).catch(() => {});
  };

  const handleClear = async () => {
    await api.clearAnnotations().catch(() => {});
  };

  const handleToggleInteractive = async () => {
    await api.setOverlayInteractive(!interactive).catch(() => {});
  };

  const handleOpenSettings = async () => {
    await api.openSettingsWindow().catch(() => {});
  };

  const handleQuit = async () => {
    await api.quitApp().catch(() => {});
  };

  const selectedModelKey =
    runtime && runtime.configured_model && runtime.configured_model !== "auto"
      ? `${runtime.configured_provider}::${runtime.configured_model}`
      : "auto";

  const handleModelChange = async (value: string) => {
    if (value === "auto") {
      const preferredProvider =
        models.find((m) => m.provider === "codex_cli")?.provider ??
        models[0]?.provider ??
        runtime?.configured_provider ??
        "ollama";
      const updated = await api
        .selectModel(preferredProvider, "auto", null)
        .catch(() => null);
      if (updated) setRuntime(updated);
      return;
    }
    const chosen = models.find((m) => `${m.provider}::${m.name}` === value);
    if (!chosen) return;
    const updated = await api
      .selectModel(
        chosen.provider,
        chosen.name,
        chosen.provider === "codex_cli" ? null : chosen.base_url
      )
      .catch(() => null);
    if (updated) setRuntime(updated);
  };

  const formatModelLabel = (m: LocalModelInfo) => {
    const raw = m.display_name || m.name;
    return raw.replace(/^GPT-/i, "");
  };

  return (
    <div className="flex h-screen w-screen flex-col items-center bg-transparent px-2 pt-2">
      <form
        onSubmit={handleSubmit}
        onPointerDown={(e) => {
          const target = e.target as HTMLElement | null;
          if (
            target &&
            !target.closest("button, select, option, [data-grip-handle]")
          ) {
            focusInputNow();
          }
        }}
        className="flex h-[56px] w-full items-center gap-1.5 rounded-2xl border border-white/15 bg-slate-950/90 px-2.5 text-slate-100 shadow-2xl backdrop-blur-xl"
      >
        {/* Drag handle + Privacy indicator */}
        <div
          data-grip-handle
          data-tauri-drag-region={isLayerShell ? undefined : true}
          onPointerDown={handleGripPointerDown}
          onPointerMove={handleGripPointerMove}
          onPointerUp={handleGripPointerEnd}
          onPointerCancel={handleGripPointerEnd}
          title="Ziehen, um die Eingabeleiste zu verschieben"
          className="flex h-9 cursor-grab items-center gap-1.5 rounded-lg px-1 text-slate-400 select-none active:cursor-grabbing"
        >
          <GripVertical
            data-tauri-drag-region={isLayerShell ? undefined : true}
            className="pointer-events-none h-4 w-4 shrink-0 text-slate-500"
          />
          <span
            data-tauri-drag-region={isLayerShell ? undefined : true}
            title={
              captureActive
                ? `Bildschirmaufnahme aktiv (${MODE_LABELS[currentMode]})`
                : "Bereit — keine Hintergrundaufnahme"
            }
            className={`h-2.5 w-2.5 shrink-0 rounded-full transition ${
              captureActive
                ? "animate-pulse bg-amber-400 shadow-[0_0_8px_#fbbf24]"
                : "bg-emerald-400/75"
            }`}
          />
        </div>

        {/* Prompt input */}
        <input
          ref={inputRef}
          autoFocus
          type="text"
          value={prompt}
          disabled={busy}
          onPointerDown={() => focusInputNow()}
          onMouseDown={() => focusInputNow()}
          onChange={(e) => {
            setPrompt(e.target.value);
            if (historyIndex !== -1) setHistoryIndex(-1);
          }}
          onKeyDown={handleInputKeyDown}
          placeholder={
            micHint
              ? "Diktieren (in Vorbereitung — bald verfügbar)"
              : isGuide
                ? session.guide_active
                  ? "Nachfragen oder Enter für nächsten Schritt..."
                  : "Ziel beschreiben (Schritt-für-Schritt-Guide)..."
                : session.memory_turns > 0
                  ? "Folgefrage stellen (Kontext aktiv, ↑/↓ Verlauf)..."
                  : "Frag etwas zu deinem Bildschirm..."
          }
          className="min-w-0 flex-1 cursor-text bg-transparent px-1.5 text-[13.5px] text-white placeholder-slate-400 outline-none select-text disabled:opacity-60"
        />

        {/* Clear 2-way Ask vs. Guide mode switcher */}
        <div
          role="group"
          aria-label="Modus wählen"
          className="flex shrink-0 items-center rounded-lg bg-white/6 p-0.5 ring-1 ring-white/10"
        >
          <button
            type="button"
            onClick={() => void handleSelectMode("ask")}
            title="Ask: Einzelfragen & Folgefragen mit Gedächtnis"
            className={`rounded-md px-2 py-0.5 text-[10.5px] font-semibold tracking-wide uppercase transition ${
              !isGuide
                ? "bg-amber-400/25 text-amber-200 ring-1 ring-amber-400/40"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            Ask
          </button>
          <button
            type="button"
            onClick={() => void handleSelectMode("guide")}
            title="Guide: Interaktive Schritt-für-Schritt-Führung mit Auto-Erkennung"
            className={`rounded-md px-2 py-0.5 text-[10.5px] font-semibold tracking-wide uppercase transition ${
              isGuide
                ? "bg-cyan-400/25 text-cyan-200 ring-1 ring-cyan-400/40"
                : "text-slate-400 hover:text-slate-200"
            }`}
          >
            Guide
          </button>
        </div>

        {/* Quick inline Model Picker (appearance-none so WebKitGTK keeps dark glass styling) */}
        <div className="relative shrink-0">
          <select
            aria-label="Modell wählen"
            value={selectedModelKey}
            disabled={busy}
            onChange={(e) => void handleModelChange(e.target.value)}
            title="Vision-Modell schnell wechseln (Auto bevorzugt effiziente Vision-Modelle wie Terra)"
            style={{ colorScheme: "dark" }}
            className="h-7 max-w-[128px] cursor-pointer appearance-none truncate rounded-lg border border-white/15 bg-slate-900/95 pr-6 pl-2.5 text-[11px] font-medium text-slate-100 outline-none transition hover:border-white/30 hover:bg-slate-800/95 focus:border-amber-400/60 disabled:opacity-50"
          >
            <option value="auto" className="bg-slate-950 text-slate-100">
              Auto (Fast)
            </option>
            {models.map((m) => {
              const val = `${m.provider}::${m.name}`;
              return (
                <option
                  key={val}
                  value={val}
                  className="bg-slate-950 text-slate-100"
                >
                  {formatModelLabel(m)}
                </option>
              );
            })}
            {selectedModelKey !== "auto" &&
              !models.some(
                (m) => `${m.provider}::${m.name}` === selectedModelKey
              ) && (
                <option
                  value={selectedModelKey}
                  className="bg-slate-950 text-slate-100"
                >
                  {runtime?.configured_model}
                </option>
              )}
          </select>
          <ChevronDown className="pointer-events-none absolute top-1/2 right-1.5 h-3.5 w-3.5 -translate-y-1/2 text-slate-400" />
        </div>

        {/* Compact Guide controls while Guide is active */}
        {isGuide && session.guide_active && (
          <div
            role="group"
            aria-label="Guide-Steuerung"
            className="flex shrink-0 items-center gap-0.5 rounded-lg bg-cyan-400/10 p-0.5 ring-1 ring-cyan-400/30"
          >
            <button
              type="button"
              onClick={() => void handleAdvanceGuide()}
              disabled={busy}
              title="Weiter: Bildschirm jetzt prüfen & nächsten Guide-Schritt zeigen"
              className="flex h-7 w-7 items-center justify-center rounded-md text-cyan-200 transition hover:bg-cyan-400/25 disabled:opacity-40"
            >
              <StepForward className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => void handleToggleGuidePause()}
              title={
                session.guide_paused
                  ? "Guide-Auto-Erkennung fortsetzen"
                  : "Guide-Auto-Erkennung pausieren"
              }
              className={`flex h-7 w-7 items-center justify-center rounded-md transition ${
                session.guide_paused
                  ? "bg-amber-400/25 text-amber-200 hover:bg-amber-400/35"
                  : "text-cyan-200 hover:bg-cyan-400/25"
              }`}
            >
              {session.guide_paused ? (
                <Play className="h-3.5 w-3.5" />
              ) : (
                <Pause className="h-3.5 w-3.5" />
              )}
            </button>
            <button
              type="button"
              onClick={() => void handleStopGuide()}
              title="Guide beenden (Ask-Kontext bleibt erhalten)"
              className="flex h-7 w-7 items-center justify-center rounded-md text-slate-300 transition hover:bg-rose-500/25 hover:text-rose-200"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        )}

        {/* Mic dictation toggle (honestly marked as in preparation) */}
        <button
          type="button"
          onClick={() => {
            setMicHint(true);
            window.setTimeout(() => setMicHint(false), 2600);
          }}
          title="Diktieren (in Vorbereitung)"
          className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-lg transition ${
            micHint
              ? "bg-amber-500/20 text-amber-200 ring-1 ring-amber-400/40"
              : "text-slate-500 hover:bg-white/8 hover:text-slate-300"
          }`}
        >
          <Mic className="h-4 w-4" />
        </button>

        {/* Send or Cancel button */}
        {busy ? (
          <button
            type="button"
            onClick={() => void handleCancel()}
            title="Laufende Anfrage abbrechen (Esc)"
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-rose-500 text-white shadow-[0_0_12px_rgba(244,63,94,0.45)] transition hover:bg-rose-400"
          >
            <Square className="h-3.5 w-3.5 fill-current" />
          </button>
        ) : (
          <button
            type="submit"
            disabled={!prompt.trim()}
            title="Bildschirm aufnehmen & fragen (Enter)"
            className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-amber-400 text-slate-950 transition hover:bg-amber-300 disabled:bg-white/10 disabled:text-slate-500"
          >
            <Send className="h-3.5 w-3.5" />
          </button>
        )}

        <div className="mx-0.5 h-5 w-px bg-white/10" />

        {/* Built-in Demo cycler */}
        <button
          type="button"
          onClick={handleRunDemo}
          disabled={busy}
          title="Demo-Overlay testen (wechselt zwischen UI-Pfeilen & Mathe-Herleitung)"
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-violet-300 transition hover:bg-violet-500/20 hover:text-violet-200 disabled:opacity-40"
        >
          <Sparkles className="h-4 w-4" />
        </button>

        {/* Toggle interactive overlay mode */}
        <button
          type="button"
          onClick={handleToggleInteractive}
          title={
            interactive
              ? "Overlay interaktiv (klicken für Durchklick-Modus)"
              : "Mit Overlay-Karten interagieren (LaTeX kopieren / schließen)"
          }
          className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-lg transition ${
            interactive
              ? "bg-amber-400/25 text-amber-300 ring-1 ring-amber-400/50"
              : "text-slate-300 hover:bg-white/10 hover:text-white"
          }`}
        >
          <MousePointerClick className="h-4 w-4" />
        </button>

        {/* Clear overlay & reset session memory */}
        <button
          type="button"
          onClick={handleClear}
          disabled={
            annotationCount === 0 &&
            !lastError &&
            session.memory_turns === 0 &&
            !session.guide_active
          }
          title={`Overlay & Gedächtnis zurücksetzen (Esc / ${modKey}+Shift+X)`}
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-slate-300 transition hover:bg-rose-500/20 hover:text-rose-300 disabled:opacity-35"
        >
          <Eraser className="h-4 w-4" />
        </button>

        {/* Settings */}
        <button
          type="button"
          onClick={handleOpenSettings}
          title="Einstellungen"
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-slate-300 transition hover:bg-white/10 hover:text-white"
        >
          <Settings className="h-4 w-4" />
        </button>

        {/* Quit Overmark */}
        <button
          type="button"
          onClick={handleQuit}
          title="Overmark beenden"
          className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg text-slate-400 transition hover:bg-rose-500/20 hover:text-rose-300"
        >
          <Power className="h-4 w-4" />
        </button>
      </form>

      {/* Multi-line status, Guide instruction, or error pill beneath the floating bar */}
      {lastError ? (
        <div className="mt-1.5 flex max-w-full items-start gap-1.5 rounded-2xl border border-rose-500/40 bg-slate-950/92 px-3 py-1 text-[11.5px] leading-snug text-rose-300 shadow-lg backdrop-blur-md">
          <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
          <span className="line-clamp-3 min-w-0 flex-1 whitespace-normal break-words">
            {lastError}
          </span>
        </div>
      ) : statusMessage || session.guide_active || session.memory_turns > 0 ? (
        <div className="mt-1.5 flex max-w-full items-start gap-2 rounded-2xl border border-white/10 bg-slate-950/90 px-3 py-1 text-[11.5px] leading-snug text-slate-200 shadow-lg backdrop-blur-md">
          {busy && (
            <Loader2 className="mt-0.5 h-3 w-3 shrink-0 animate-spin text-amber-400" />
          )}
          {session.guide_active && (
            <span
              className={`mt-0.5 shrink-0 rounded px-1.5 py-0.5 font-semibold text-[10px] ${
                session.guide_paused
                  ? "bg-amber-400/20 text-amber-200"
                  : "bg-cyan-400/20 text-cyan-200"
              }`}
            >
              {session.guide_paused
                ? `Guide · Pausiert (Schritt ${Math.max(1, session.guide_step)})`
                : `Guide · Schritt ${Math.max(1, session.guide_step)}`}
            </span>
          )}
          {!session.guide_active && session.memory_turns > 0 && (
            <span className="mt-0.5 shrink-0 rounded bg-amber-400/15 px-1.5 py-0.5 text-[10px] font-medium text-amber-200">
              {session.memory_turns}{" "}
              {session.memory_turns === 1 ? "Runde" : "Runden"}
            </span>
          )}
          {statusMessage && (
            <span className="line-clamp-3 min-w-0 flex-1 whitespace-normal break-words">
              {statusMessage}
            </span>
          )}
          {activeModel && !busy && (
            <span className="mt-0.5 shrink-0 rounded bg-white/8 px-1.5 py-0.5 font-mono text-[10px] text-slate-400">
              {activeModel}
            </span>
          )}
        </div>
      ) : null}
    </div>
  );
}
