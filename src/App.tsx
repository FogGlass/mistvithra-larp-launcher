import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errorText } from "./lib/api";
import { AppContext, useApp, type Tone } from "./lib/app-context";
import { I18nContext, translate, useT, type Lang } from "./i18n";
import type { Bootstrap, ComponentProgress, Config, GameStatus, UpdatePrefs, UpdateState } from "./types";
import { Icon } from "./components/ui";
import { Sidebar } from "./components/Sidebar";
import { Overview } from "./pages/Overview";
import { Directories } from "./pages/Directories";
import { Diagnostics } from "./pages/Diagnostics";
import { Advanced } from "./pages/Advanced";

export type PageId = "overview" | "directories" | "diagnostics";

interface ToastState {
  id: number;
  text: string;
  tone: Tone;
}

export default function App() {
  const [data, setData] = useState<Bootstrap | null>(null);
  const [error, setError] = useState("");
  const [busy, setBusy] = useState<string | null>(null);
  const [page, setPage] = useState<PageId>("overview");
  const [advancedOpen, setAdvancedOpen] = useState(false);
  const [toastState, setToastState] = useState<ToastState | null>(null);
  const [progress, setProgress] = useState<ComponentProgress | null>(null);
  const toastId = useRef(0);

  const lang: Lang = data?.config.language === "en-US" ? "en-US" : "zh-CN";
  const t = useCallback(
    (key: string, vars?: Record<string, string | number>) => translate(lang, key, vars),
    [lang],
  );

  const toast = useCallback((text: string, tone: Tone = "info") => {
    toastId.current += 1;
    setToastState({ id: toastId.current, text, tone });
  }, []);

  useEffect(() => {
    if (!toastState) return;
    const timer = window.setTimeout(() => setToastState(null), 4200);
    return () => window.clearTimeout(timer);
  }, [toastState]);

  const refresh = useCallback(async () => {
    const next = await api.bootstrap();
    setData(next);
    setError("");
  }, []);

  useEffect(() => {
    refresh().catch((cause) => setError(errorText(cause)));
  }, [refresh]);

  const run = useCallback(
    async (key: string, fn: () => Promise<unknown>, success?: string) => {
      setBusy(key);
      try {
        const result = await fn();
        if (success) toast(success, "ok");
        return result;
      } catch (cause) {
        toast(errorText(cause), "error");
        return undefined;
      } finally {
        setBusy(null);
      }
    },
    [toast],
  );

  // Live updates from the backend.
  useEffect(() => {
    const disposers: Array<() => void> = [];
    let alive = true;
    const track = (promise: Promise<() => void>) => {
      promise.then((unlisten) => {
        if (alive) disposers.push(unlisten);
        else unlisten();
      });
    };
    track(
      listen<UpdateState>("update:state", (event) => {
        setData((current) => (current ? { ...current, update: event.payload } : current));
      }),
    );
    track(
      listen<GameStatus>("game:state", (event) => {
        setData((current) => (current ? { ...current, gameRunning: event.payload.running } : current));
        api.bootstrap().then(setData).catch(() => undefined);
      }),
    );
    track(
      listen<ComponentProgress>("component:progress", (event) => {
        setProgress(event.payload.progress >= 1 ? null : event.payload);
      }),
    );
    track(
      listen("bootstrap:stale", () => {
        api.bootstrap().then(setData).catch(() => undefined);
      }),
    );
    return () => {
      alive = false;
      disposers.forEach((dispose) => dispose());
    };
  }, []);

  // Appearance: follows the system when set to auto.
  const appearance = data?.config.appearance ?? "auto";
  useEffect(() => {
    const root = document.documentElement;
    const media = window.matchMedia("(prefers-color-scheme: dark)");
    const apply = () => {
      const dark = appearance === "dark" || (appearance === "auto" && media.matches);
      root.dataset.theme = dark ? "dark" : "light";
      root.style.colorScheme = dark ? "dark" : "light";
    };
    apply();
    if (appearance !== "auto") return;
    media.addEventListener("change", apply);
    return () => media.removeEventListener("change", apply);
  }, [appearance]);

  useEffect(() => {
    document.documentElement.lang = lang === "en-US" ? "en" : "zh-CN";
  }, [lang]);

  // Desktop keyboard conventions: Ctrl+1/2/3 switch pages, Ctrl+, opens settings.
  useEffect(() => {
    const onKey = (event: KeyboardEvent) => {
      if (!(event.ctrlKey || event.metaKey) || event.altKey) return;
      if (event.key === "1") {
        event.preventDefault();
        setPage("overview");
      } else if (event.key === "2") {
        event.preventDefault();
        setPage("directories");
      } else if (event.key === "3") {
        event.preventDefault();
        setPage("diagnostics");
      } else if (event.key === ",") {
        event.preventDefault();
        setAdvancedOpen(true);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);

  const updateConfig = useCallback(
    async (patch: Partial<Config>) => {
      if (!data) return;
      const next = { ...data.config, ...patch };
      setData({ ...data, config: next });
      try {
        const saved = await api.saveConfig(next);
        setData(saved);
      } catch (cause) {
        toast(errorText(cause), "error");
        await refresh().catch(() => undefined);
      }
    },
    [data, refresh, toast],
  );

  const updatePrefs = useCallback(
    async (patch: Partial<UpdatePrefs>) => {
      if (!data) return;
      const next = { ...data.config.update, ...patch };
      try {
        const saved = await api.updatePrefs(next);
        setData(saved);
      } catch (cause) {
        toast(errorText(cause), "error");
      }
    },
    [data, toast],
  );

  const openAdvanced = useCallback(() => setAdvancedOpen(true), []);

  const apiValue = useMemo(() => {
    if (!data) return null;
    return {
      data,
      busy,
      run,
      navigate: setPage,
      setData,
      updateConfig,
      updatePrefs,
      refresh,
      toast,
      openAdvanced,
    };
  }, [data, busy, run, updateConfig, updatePrefs, refresh, toast, openAdvanced]);

  const pageTitle =
    page === "overview"
      ? t("nav.overview")
      : page === "directories"
        ? t("nav.directories")
        : t("nav.diagnostics");

  if (error && !data) {
    return (
      <div className="boot">
        <div className="boot-card">
          <h1>{t("app.name")}</h1>
          <p className="boot-error">{error}</p>
          <button className="btn btn-primary btn-md" onClick={() => refresh().catch(() => undefined)}>
            <span>{t("common.retry")}</span>
          </button>
        </div>
      </div>
    );
  }

  if (!data || !apiValue) {
    return (
      <div className="boot">
        <div className="boot-card">
          <div className="boot-spinner" />
          <p>{t("common.loading")}</p>
        </div>
      </div>
    );
  }

  return (
    <I18nContext.Provider value={{ lang, t }}>
      <AppContext.Provider value={apiValue}>
        <div className="app">
          <Sidebar page={page} onNavigate={setPage} />
          <main className="main">
            <header className="topbar">
              <div className="topbar-heading">
                <h1 className="topbar-title">{pageTitle}</h1>
                <p className="topbar-subtitle" title={data.install?.path}>
                  {data.install ? data.install.path : t("dirs.installNone")}
                </p>
              </div>
              <div className="topbar-actions">
                <UpdateChip onOpen={() => setPage("diagnostics")} />
                <GameChip />
              </div>
            </header>
            <div className="content">
              {page === "overview" ? <Overview /> : null}
              {page === "directories" ? <Directories /> : null}
              {page === "diagnostics" ? <Diagnostics /> : null}
            </div>
          </main>
          {advancedOpen ? <Advanced onClose={() => setAdvancedOpen(false)} /> : null}
          {progress ? (
            <div className="component-progress" role="status" aria-live="polite">
              <span className="component-progress-text">{progress.message}</span>
              <div className="component-progress-bar">
                <div style={{ width: `${Math.round(progress.progress * 100)}%` }} />
              </div>
            </div>
          ) : null}
          {toastState ? (
            <div className={`toast toast-${toastState.tone}`} role="status" aria-live="polite">
              <Icon
                name={toastState.tone === "error" ? "alert" : toastState.tone === "ok" ? "check" : "info"}
                size={15}
              />
              <span>{toastState.text}</span>
            </div>
          ) : null}
        </div>
      </AppContext.Provider>
    </I18nContext.Provider>
  );
}

const STATUS_KEY: Record<string, string> = {
  idle: "Idle",
  checking: "Checking",
  uptodate: "Uptodate",
  available: "Available",
  downloading: "Downloading",
  ready: "Ready",
  applying: "Applying",
  updated: "Updated",
  failed: "Failed",
  skipped: "Skipped",
  deferred: "Deferred",
  blocked: "Blocked",
};

function UpdateChip({ onOpen }: { onOpen: () => void }) {
  const { data } = useApp();
  const { t } = useT();
  const state = data.update;
  const tone =
    state.status === "available" || state.status === "ready" || state.status === "downloading"
      ? "accent"
      : state.status === "failed" || state.status === "blocked"
        ? "warn"
        : "plain";
  const label = t(`update.status${STATUS_KEY[state.status] ?? "Idle"}`);
  return (
    <button type="button" className={`chip chip-${tone}`} onClick={onOpen} title={state.message || label}>
      <span className={`chip-dot dot-${tone}`} aria-hidden="true" />
      <span>{label}</span>
      {(state.status === "available" || state.status === "ready") && state.availableVersion ? (
        <span className="chip-value">v{state.availableVersion}</span>
      ) : null}
    </button>
  );
}

function GameChip() {
  const { data } = useApp();
  const { t } = useT();
  return (
    <span className={`chip ${data.gameRunning ? "chip-live" : "chip-plain"}`}>
      <span className={`chip-dot ${data.gameRunning ? "dot-live" : "dot-plain"}`} aria-hidden="true" />
      <span>{data.gameRunning ? t("common.running") : t("common.ready")}</span>
    </span>
  );
}
