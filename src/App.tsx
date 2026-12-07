import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";
import { api, errorText } from "./lib/api";
import { AppContext, useApp, type Tone } from "./lib/app-context";
import { I18nContext, translate, useT, type Lang } from "./i18n";
import { statusView } from "./lib/update-status";
import type { Bootstrap, ComponentProgress, Config, GameStatus, UpdatePrefs, UpdateState } from "./types";
import { Icon, Button, Modal } from "./components/ui";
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
  const [stopOpen, setStopOpen] = useState(false);
  const [stopTitle, setStopTitle] = useState("");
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
  const requestStopGame = useCallback(() => {
    setStopOpen(true);
    setStopTitle("");
    // The game window title carries the running build, e.g. `LarpCity v1.2.3`.
    api
      .gameStatus()
      .then((status) => setStopTitle(status.windowTitle || ""))
      .catch(() => undefined);
  }, []);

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
      requestStopGame,
    };
  }, [data, busy, run, updateConfig, updatePrefs, refresh, toast, openAdvanced, requestStopGame]);

  // The process list is the only authority on "is the game running", so poll it:
  // the watcher of a run started by this launcher is not the only way a game can
  // end (closed externally, started by series-x.cmd, ...). Poll fast while it is
  // running so the state cannot stick.
  const running = data?.gameRunning ?? false;
  const runningRef = useRef(running);
  runningRef.current = running;
  useEffect(() => {
    let alive = true;
    let timer = 0;
    const schedule = (ms: number) => {
      timer = window.setTimeout(tick, ms);
    };
    const tick = async () => {
      if (!alive) return;
      let next = 3000;
      try {
        const status = await api.gameStatus();
        if (!alive) return;
        if (status.running !== runningRef.current) {
          const refreshed = await api.bootstrap();
          if (alive) setData(refreshed);
        }
        next = status.running ? 2500 : 3000;
      } catch {
        // A transient failure just means we try again on the next tick.
      }
      if (alive) schedule(next);
    };
    schedule(1500);
    return () => {
      alive = false;
      window.clearTimeout(timer);
    };
  }, []);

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
          <Modal
            open={stopOpen}
            title={
              stopTitle
                ? t("overview.stopTitleWith", { title: stopTitle })
                : t("overview.stopTitle")
            }
            onClose={() => setStopOpen(false)}
            footer={
              <>
                <Button variant="ghost" onClick={() => setStopOpen(false)}>
                  {t("common.cancel")}
                </Button>
                <Button
                  variant="danger"
                  onClick={async () => {
                    setStopOpen(false);
                    const next = await run("stop", () => api.stopGame());
                    if (next) setData(next as Bootstrap);
                    toast(t("overview.stopDone"), "ok");
                  }}
                >
                  {t("overview.stopConfirm")}
                </Button>
              </>
            }
          >
            <p className="prose">{t("overview.stopBody")}</p>
          </Modal>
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

function UpdateChip({ onOpen }: { onOpen: () => void }) {
  const { data } = useApp();
  const { t } = useT();
  const state = data.update;
  // Same derivation as the diagnostics card: the comparison decides the label.
  const view = statusView(state);
  const tone =
    view.tone === "ok"
      ? "plain"
      : view.tone === "warn" || view.tone === "error"
        ? "warn"
        : view.tone === "info"
          ? "accent"
          : "plain";
  const label = t(view.key);
  const showVersion = state.relation === "newer" && state.latestVersion.length > 0;
  return (
    <button type="button" className={`chip chip-${tone}`} onClick={onOpen} title={state.message || label}>
      <span className={`chip-dot dot-${tone}`} aria-hidden="true" />
      <span>{label}</span>
      {showVersion ? <span className="chip-value">v{state.latestVersion}</span> : null}
    </button>
  );
}

function GameChip() {
  const { data, requestStopGame } = useApp();
  const { t } = useT();
  if (!data.gameRunning) {
    return (
      <span className="chip chip-plain">
        <span className="chip-dot dot-plain" aria-hidden="true" />
        <span>{t("common.ready")}</span>
      </span>
    );
  }
  return (
    <button
      type="button"
      className="chip chip-live chip-action"
      onClick={requestStopGame}
      title={t("overview.stopBody")}
    >
      <span className="chip-dot dot-live" aria-hidden="true" />
      <Icon name="close" size={12} />
      <span>{t("overview.stopGame")}</span>
    </button>
  );
}
