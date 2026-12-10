import { useEffect, useState } from "react";
import { useApp } from "../lib/app-context";
import { useT } from "../i18n";
import { api } from "../lib/api";
import { formatBytes, formatTimestamp, formatTime } from "../lib/format";
import { codeTable, diagnose } from "../lib/diagnostics";
import { statusView } from "../lib/update-status";
import {
  Badge,
  Button,
  Card,
  Empty,
  Modal,
  Note,
  Progress,
  Row,
  Segmented,
  Stat,
  Switch,
} from "../components/ui";

const INTERVALS = [0, 5, 15, 30, 60, 360];

/** Lines whose asset regex can be edited. Order matters: specific first. */
const PATTERN_LINES = ["arc", "amd", "nv", "linux"] as const;

const lineLabel = (line: string) =>
  line === "nv" ? "NVIDIA" : line === "amd" ? "AMD" : line === "arc" ? "ARC" : line;

/** Only used by the "reset" buttons; the backend owns the real defaults. */
const defaultSources = () => [
  {
    id: "github",
    name: "GitHub",
    kind: "github" as const,
    base: "https://api.github.com",
    owner: "larpcity",
    repo: "larp",
    enabled: true,
  },
  {
    id: "gtahub",
    name: "GTAHub",
    kind: "forgejo" as const,
    base: "https://git.gtahub.st",
    owner: "gamingwithhomie69",
    repo: "larpcity",
    enabled: true,
  },
];

const defaultPatterns = (): Record<string, string> => ({
  arc: "(?i)^larp-v.*((arc|intel).*windows|windows.*(arc|intel)).*\\.zip$",
  amd: "(?i)^larp-v.*(amd.*windows|windows.*amd).*\\.zip$",
  nv: "(?i)^larp-v.*windows.*(full|update).*\\.zip$",
});

const defaultKeywords = (): Record<string, string[]> => ({
  nv: ["nvidia", "nv"],
  amd: ["amd"],
  arc: ["arc", "intel"],
  linux: ["linux"],
});

/** LARPCITY's logs are coloured with ANSI escapes; the viewer shows plain text. */
const ANSI = /\u001b\[[0-9;?]*[ -/]*[@-~]/g;
const plain = (text: string) => text.replace(ANSI, "");

export function Diagnostics() {
  const { data, busy, run, setData, updatePrefs, toast } = useApp();
  const { t, lang } = useT();
  const [logTab, setLogTab] = useState<"play" | "launcher" | "crash">("play");
  const [logText, setLogText] = useState("");
  const [logError, setLogError] = useState("");
  const [notesOpen, setNotesOpen] = useState(false);
  const [zipPath, setZipPath] = useState("");
  const [customInterval, setCustomInterval] = useState(String(data.config.update.customIntervalMinutes));
  const [calibrateOpen, setCalibrateOpen] = useState(false);
  const [lineChangeAsk, setLineChangeAsk] = useState(false);
  const [downloadDirDraft, setDownloadDirDraft] = useState(data.config.downloadDir);
  const [sourceDraft, setSourceDraft] = useState(data.config.sources);
  const [patternDraft, setPatternDraft] = useState(data.config.assetPatterns);
  const [keywordDraft, setKeywordDraft] = useState(data.config.lineKeywords);

  // Keep the editors in sync when the backend normalises a saved value.
  useEffect(() => {
    setSourceDraft(data.config.sources);
  }, [data.config.sources]);
  useEffect(() => {
    setPatternDraft(data.config.assetPatterns);
    setKeywordDraft(data.config.lineKeywords);
  }, [data.config.assetPatterns, data.config.lineKeywords]);

  const patchSource = (index: number, patch: Partial<(typeof data.config.sources)[number]>) => {
    setSourceDraft(sourceDraft.map((item, i) => (i === index ? { ...item, ...patch } : item)));
  };

  const update = data.update;
  // The status text is derived from the version comparison, never stored.
  const view = statusView(update);
  const config = data.config;
  const prefs = config.update;
  const run0 = data.lastRun;
  const diagnosis = diagnose(run0, lang);
  const table = codeTable(lang);

  useEffect(() => {
    let alive = true;
    api
      .logTail(logTab)
      .then((text) => {
        if (!alive) return;
        setLogText(plain(text));
        setLogError("");
      })
      .catch((cause) => {
        if (!alive) return;
        setLogText("");
        setLogError(String(cause));
      });
    return () => {
      alive = false;
    };
  }, [logTab, data.lastRun?.endedAt]);

  const customActive = !INTERVALS.slice(1).includes(prefs.intervalMinutes) && prefs.intervalMinutes > 0;

  return (
    <div className="stack">
      <Card
        title={t("diag.title")}
        actions={
          run0 ? (
            <Badge tone={diagnosis.severity === "ok" ? "ok" : diagnosis.severity === "warn" ? "warn" : "error"}>
              {run0.hex || t("diag.exitZero")}
            </Badge>
          ) : null
        }
      >
        {!run0 ? (
          <Empty>{t("diag.noRun")}</Empty>
        ) : (
          <>
            <div className="run-head">
              <div className={`run-code ${run0.exitCode === 0 ? "is-ok" : "is-bad"}`}>
                <span className="run-code-value">{run0.exitCode}</span>
                <span className="run-code-hex">{run0.hex || "0x00000000"}</span>
              </div>
              <div className="run-summary">
                <div className="run-title">{diagnosis.title}</div>
                <div className="run-meaning">{diagnosis.meaning}</div>
              </div>
            </div>

            {run0.closedEarly ? <Note tone="warn">{t("diag.closedEarly")}</Note> : null}
            {run0.crashOffset ? (
              <Note tone="info">{t("diag.crashOffset", { value: run0.crashOffset })}</Note>
            ) : null}

            {diagnosis.steps.length > 0 ? (
              <div className="advice">
                <div className="advice-title">{t("diag.advice")}</div>
                <ol className="advice-list">
                  {diagnosis.steps.map((step) => (
                    <li key={step}>{step}</li>
                  ))}
                </ol>
              </div>
            ) : run0.exitCode === 0 ? (
              <Note tone="ok">{t("diag.normalExit")}</Note>
            ) : null}

            <div className="stat-grid">
              <Stat label={t("diag.console")} value={run0.console || "—"} />
              <Stat label={t("diag.version")} value={run0.version || "—"} />
              <Stat label={t("diag.startedAt")} value={formatTimestamp(run0.startedAt)} />
              <Stat label={t("diag.endedAt")} value={run0.endedAt ? formatTimestamp(run0.endedAt) : "—"} />
            </div>

            <div className="button-row">
              <Button
                icon="folder"
                onClick={() => run("open-logs", () => api.openPath(data.install?.logsDir ?? ""))}
                disabled={!data.install}
              >
                {t("diag.openLogs")}
              </Button>
              <Button
                icon="folder"
                onClick={() => run("open-saves", () => api.openPath(data.install?.savesDir ?? ""))}
                disabled={!data.install}
              >
                {t("diag.openSaves")}
              </Button>
              <Button
                icon="download"
                variant="primary"
                disabled={busy === "zip" || data.gameRunning}
                onClick={async () => {
                  const result = (await run("zip", () => api.zipLogs())) as
                    | { zipPath: string }
                    | undefined;
                  if (result?.zipPath) {
                    setZipPath(result.zipPath);
                    toast(t("diag.zipDone", { path: result.zipPath }), "ok");
                  }
                }}
              >
                {busy === "zip" ? t("diag.zipWorking") : t("diag.zipLogs")}
              </Button>
              {zipPath ? (
                <Button variant="ghost" onClick={() => api.openPath(zipPath)}>
                  {t("diag.openZip")}
                </Button>
              ) : null}
            </div>
            <div className="muted small">{t("diag.zipHint")}</div>
          </>
        )}
      </Card>

      <Card title={t("diag.knownCodes")}>
        <table className="table">
          <thead>
            <tr>
              <th scope="col">{t("diag.code")}</th>
              <th scope="col">{t("diag.hex")}</th>
              <th scope="col">{t("diag.meaning")}</th>
            </tr>
          </thead>
          <tbody>
            {table.map((row) => (
              <tr key={row.code}>
                <td className="mono">{row.code}</td>
                <td className="mono">{row.hex}</td>
                <td>{row.meaning}</td>
              </tr>
            ))}
          </tbody>
        </table>
      </Card>

      <Card
        title={t("update.blockTitle")}
        subtitle={update.message || undefined}
        actions={<Badge tone={view.tone}>{t(view.key)}</Badge>}
      >
        <div className="stat-grid">
          <Stat
            label={t("update.installed")}
            value={update.installedVersion || "—"}
            hint={`${t("update.source")}：${t(SOURCE_KEYS[update.installedSource] ?? "update.sourceUnknown")}`}
            title={update.installedHash ? `${t("update.hash")}: ${update.installedHash}` : undefined}
            tone={update.relation === "unknown" ? "warn" : undefined}
          />
          <Stat
            label={t("update.latest")}
            value={update.latestVersion ? `v${update.latestVersion}` : "—"}
          />
          <Stat label={t("update.lastCheck")} value={formatTimestamp(update.lastCheck)} />
          <Stat label={t("update.nextCheck")} value={formatTime(update.nextCheck)} />
        </div>

        <div className="muted small">
          {t("update.line")}：{update.line ? lineLabel(update.line) : t("update.lineUnsupported")}
          {update.lineManual ? `（${t("update.lineManual")}）` : ""}
          {update.latestSources.length > 1
            ? ` · ${t("update.mirrorHas", { sources: update.latestSources.join("、") })}`
            : update.latestSources.length === 1
              ? ` · ${t("update.fromSource", { source: update.latestSources[0] })}`
              : ""}
        </div>

        {update.isPrerelease ? <Badge tone="warn">{t("update.betaBadge")}</Badge> : null}
        {update.needsFull ? <Note tone="warn">{t("update.lineChange")}</Note> : null}
        {update.updateOnlyRisk ? <Note tone="warn">{t("update.updateOnlyRisk")}</Note> : null}
        {update.lineUnknown ? <Note tone="info">{t("update.lineUnknown")}</Note> : null}

        {update.assetIssue === "many" ? (
          <div className="asset-list">
            <div className="muted small">{t("update.assetCandidates")}</div>
            <ul>
              {update.assetCandidates.map((asset) => (
                <li key={asset.name}>
                  <span className="mono">{asset.name}</span>
                  <span className="muted small">{formatBytes(asset.size)}</span>
                  <Button
                    size="sm"
                    onClick={() =>
                      run("asset", async () => {
                        const next = await api.selectAsset(asset.name);
                        setData(next);
                      })
                    }
                  >
                    {t("update.assetPick")}
                  </Button>
                </li>
              ))}
            </ul>
          </div>
        ) : null}
        {update.assetIssue === "none" ? <Note tone="warn">{t("update.assetNone")}</Note> : null}

        {update.versionUncertain ? (
          <Note tone="warn">
            {t("update.relUnknownModified")}
            {update.modifiedExternally ? ` — ${t("update.modifiedNote")}` : ""}
          </Note>
        ) : null}

        {update.relation === "newer" && update.skipped ? (
          <Note tone="info">{t("update.skippedHint", { version: `v${update.latestVersion}` })}</Note>
        ) : null}

        {update.relation === "newer" && update.release?.cacheLabel === "FULL" ? (
          <Note tone="warn">{t("update.cacheFullWarning")}</Note>
        ) : null}

        {update.activity === "downloading" ? (
          <div className="download-block">
            <div className="download-line">
              <span className="mono">{update.assetName || "—"}</span>
              <span className="muted">
                {formatBytes(update.downloaded)} / {formatBytes(update.total)}
              </span>
            </div>
            <Progress value={update.progress} label={t("update.statusDownloading")} />
          </div>
        ) : null}

        {update.shaMissing && !update.shaSkipped ? (
          <Note tone="warn">
            {t("update.shaMissingHint")}
            <Button
              size="sm"
              variant="danger"
              onClick={() =>
                run("skip-sha", async () => {
                  const next = await api.consentUnverifiedDownload(true);
                  setData(next);
                })
              }
            >
              {t("update.skipSha")}
            </Button>
          </Note>
        ) : null}
        {update.shaSkipped && update.downloadedSha ? (
          <div className="muted small mono">
            {t("update.computedSha", { sha: update.downloadedSha })}
          </div>
        ) : null}
        {update.downloadPath ? (
          <div className="button-row">
            <span className="muted small mono">{update.downloadPath}</span>
            <Button size="sm" variant="ghost" onClick={() => api.openDownloadDir()}>
              {t("update.openDownloadDir")}
            </Button>
          </div>
        ) : null}

        {update.pending ? (
          <Note tone="info">
            {update.applyAfter > 0
              ? t("update.pendingApplyAt", { time: formatTime(update.applyAfter) })
              : t("update.pendingManual")}
          </Note>
        ) : null}

        {update.prereleaseChannel ? <Note tone="warn">{t("update.prerelease")}</Note> : null}
        {update.needsShaderRebuild ? <Note tone="warn">{t("update.shaderRebuild")}</Note> : null}
        {update.needsCacheClear ? (
          <Note tone="warn">
            {t("update.cacheClearHint")}
            <Button
              size="sm"
              variant="danger"
              onClick={async () => {
                const next = await run("cache-amd", () => api.cacheClear(true));
                if (next) setData(next as typeof data);
              }}
            >
              {t("update.clearCacheNow")}
            </Button>
          </Note>
        ) : null}
        {update.backoffUntil > 0 ? (
          <Note tone="warn">
            {t("update.rateLimited", {
              time: formatTime(update.backoffUntil),
              reason: update.backoffReason || update.message,
            })}
          </Note>
        ) : null}
        {update.rateRemaining >= 0 ? (
          <div className="muted small">{t("update.rateLimit", { value: update.rateRemaining })}</div>
        ) : null}
        {data.gameRunning ? <Note tone="warn">{t("update.disabledDuringGame")}</Note> : null}

        <div className="button-row">
          <Button
            icon="refresh"
            disabled={update.activity === "checking" || data.gameRunning}
            onClick={() => run("check", () => api.updateCheck())}
          >
            {update.activity === "checking" ? t("update.statusChecking") : t("update.checkNow")}
          </Button>
          {update.relation === "newer" && !update.pending ? (
            <Button icon="download" onClick={() => run("download", () => api.updateDownload())}>
              {t("update.download")}
            </Button>
          ) : null}
          {update.shaMissing && !update.shaSkipped ? (
          <Note tone="warn">
            {t("update.shaMissingHint")}
            <Button
              size="sm"
              variant="danger"
              onClick={() =>
                run("skip-sha", async () => {
                  const next = await api.consentUnverifiedDownload(true);
                  setData(next);
                })
              }
            >
              {t("update.skipSha")}
            </Button>
          </Note>
        ) : null}
        {update.shaSkipped && update.downloadedSha ? (
          <div className="muted small mono">
            {t("update.computedSha", { sha: update.downloadedSha })}
          </div>
        ) : null}
        {update.downloadPath ? (
          <div className="button-row">
            <span className="muted small mono">{update.downloadPath}</span>
            <Button size="sm" variant="ghost" onClick={() => api.openDownloadDir()}>
              {t("update.openDownloadDir")}
            </Button>
          </div>
        ) : null}

        {update.pending ? (
            <Button
              variant="primary"
              disabled={busy === "apply"}
              onClick={async () => {
                // Crossing lines means a different shader translator: offer to
                // drop the old cache in the same step instead of after a stutter.
                if (update.needsFull) {
                  setLineChangeAsk(true);
                  return;
                }
                const next = (await run("apply", () => api.updateApply(true))) as typeof data | undefined;
                if (next) {
                  setData(next);
                  toast(t("toast.done"), "ok");
                }
              }}
            >
              {t("update.applyNow")}
            </Button>
          ) : null}
          {update.release ? (
            <Button icon="external" onClick={() => setNotesOpen(true)}>
              {t("update.viewNotes")}
            </Button>
          ) : null}
          {update.relation === "newer" && !update.skipped && update.latestVersion ? (
            <Button
              variant="ghost"
              onClick={async () => {
                const next = (await run("skip", () => api.updateSkip(update.latestVersion))) as
                  | typeof data
                  | undefined;
                if (next) setData(next);
              }}
            >
              {t("update.skip")}
            </Button>
          ) : null}
          <Button icon="sliders" onClick={() => setCalibrateOpen(true)}>
            {t("update.calibrate")}
          </Button>
          <Button
            icon="undo"
            variant="ghost"
            disabled={busy === "rollback" || data.gameRunning}
            onClick={async () => {
              const next = (await run("rollback", () => api.updateRollback())) as typeof data | undefined;
              if (next) {
                setData(next);
                toast(t("toast.done"), "ok");
              }
            }}
          >
            {t("update.rollback")}
          </Button>
        </div>

        <div className="prefs">
          <Row label={t("update.line")} description={t("update.lineHint")}>
            <div className="button-row">
              <select
                className="select"
                aria-label={t("update.line")}
                value={config.route}
                onChange={(event) => {
                  const value = event.target.value;
                  run("route", async () => {
                    const next = await api.setRoute(value);
                    setData(next);
                  });
                }}
              >
                <option value="auto">
                  {t("update.lineAuto")}
                  {update.line ? `（${lineLabel(update.line)}）` : ""}
                </option>
                <option value="nv">NVIDIA</option>
                <option value="amd">AMD</option>
                <option value="arc">ARC</option>
              </select>
              {!update.line ? <span className="muted small">{t("update.lineUnsupported")}</span> : null}
            </div>
          </Row>

          <Row label={t("update.includeBeta")} description={t("update.includeBetaHint")}>
            <Switch
              label={t("update.includeBeta")}
              checked={config.includePrerelease}
              onChange={(next) =>
                run("beta", async () => {
                  const updated = await api.saveConfig({ ...config, includePrerelease: next });
                  setData(updated);
                })
              }
            />
          </Row>

          <Row label={t("update.sources")} description={t("update.sourcesHint")}>
            <span className="muted small">
              {update.mirror || "—"}
            </span>
          </Row>
          <div className="source-list">
            {config.sources.map((source, index) => (
              <div className="source-row" key={source.id}>
                <Switch
                  label={source.name}
                  checked={source.enabled}
                  onChange={(next) => {
                    const sources = config.sources.map((item, i) =>
                      i === index ? { ...item, enabled: next } : item,
                    );
                    run("sources", async () => {
                      const updated = await api.setSources(sources);
                      setData(updated);
                    });
                  }}
                />
                <span className="source-name">{source.name}</span>
                <input
                  className="input"
                  value={source.base}
                  aria-label={`${source.name} base`}
                  onChange={(event) => patchSource(index, { base: event.target.value })}
                />
                <input
                  className="input input-narrow"
                  value={source.owner}
                  aria-label={`${source.name} owner`}
                  onChange={(event) => patchSource(index, { owner: event.target.value })}
                />
                <input
                  className="input input-narrow"
                  value={source.repo}
                  aria-label={`${source.name} repo`}
                  onChange={(event) => patchSource(index, { repo: event.target.value })}
                />
              </div>
            ))}
            <div className="button-row">
              <Button
                size="sm"
                disabled={busy === "sources"}
                onClick={() =>
                  run("sources", async () => {
                    const updated = await api.setSources(sourceDraft);
                    setData(updated);
                  })
                }
              >
                {t("update.sourcesSave")}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => setSourceDraft(defaultSources())}
              >
                {t("update.sourcesReset")}
              </Button>
            </div>
          </div>

          <Row label={t("update.downloadDir")} description={t("update.downloadDirHint")}>
            <div className="button-row">
              <input
                className="input"
                value={downloadDirDraft}
                placeholder={t("update.downloadDirDefault")}
                aria-label={t("update.downloadDir")}
                onChange={(event) => setDownloadDirDraft(event.target.value)}
                onBlur={() =>
                  run("download-dir", async () => {
                    const next = await api.saveConfig({
                      ...config,
                      downloadDir: downloadDirDraft.trim(),
                    });
                    setData(next);
                  })
                }
              />
              <Button size="sm" variant="ghost" onClick={() => api.openDownloadDir()}>
                {t("update.openDownloadDir")}
              </Button>
            </div>
          </Row>

          <Row label={t("update.preferredSource")} description={t("update.preferredSourceHint")}>
            <select
              className="select"
              aria-label={t("update.preferredSource")}
              value={config.sourcePriority[0] ?? ""}
              onChange={(event) => {
                const first = event.target.value;
                const rest = config.sources
                  .filter((source) => source.enabled && source.id !== first)
                  .map((source) => source.id);
                run("priority", async () => {
                  const next = await api.saveConfig({
                    ...config,
                    sourcePriority: first ? [first, ...rest] : [],
                  });
                  setData(next);
                });
              }}
            >
              <option value="">{t("update.sourceOrderDefault")}</option>
              {config.sources
                .filter((source) => source.enabled)
                .map((source) => (
                  <option key={source.id} value={source.id}>
                    {source.name}
                  </option>
                ))}
            </select>
          </Row>

          {update.sourceErrors.length > 0 ? (
            <Note tone="warn">
              <div>{t("update.sourceErrors")}</div>
              <ul className="error-list">
                {update.sourceErrors.map((item) => (
                  <li key={item.source}>
                    <span className="mono">{item.source}</span>：{item.error}
                  </li>
                ))}
              </ul>
            </Note>
          ) : null}

          <details className="rules">
            <summary>{t("update.rules")}</summary>
            <p className="muted small">{t("update.rulesHint")}</p>
            {PATTERN_LINES.map((line) => (
              <div className="rule-row" key={line}>
                <span className="mono rule-label">{line.toUpperCase()}</span>
                <input
                  className="input"
                  value={patternDraft[line] ?? ""}
                  aria-label={`${line} pattern`}
                  onChange={(event) =>
                    setPatternDraft({ ...patternDraft, [line]: event.target.value })
                  }
                />
                <input
                  className="input"
                  value={(keywordDraft[line] ?? []).join(",")}
                  aria-label={`${line} keywords`}
                  onChange={(event) =>
                    setKeywordDraft({
                      ...keywordDraft,
                      [line]: event.target.value
                        .split(",")
                        .map((word) => word.trim())
                        .filter(Boolean),
                    })
                  }
                />
              </div>
            ))}
            <div className="button-row">
              <Button
                size="sm"
                disabled={busy === "rules"}
                onClick={() =>
                  run("rules", async () => {
                    const updated = await api.setUpdateRules(keywordDraft, patternDraft);
                    setData(updated);
                  })
                }
              >
                {t("update.rulesSave")}
              </Button>
              <Button
                size="sm"
                variant="ghost"
                onClick={() => {
                  setPatternDraft(defaultPatterns());
                  setKeywordDraft(defaultKeywords());
                }}
              >
                {t("update.sourcesReset")}
              </Button>
            </div>
          </details>

          <Row label={t("update.interval")}>
            <div className="button-row">
              <select
                className="select"
                value={customActive ? -1 : prefs.intervalMinutes}
                onChange={(event) => {
                  const value = Number(event.target.value);
                  if (value === -1) {
                    updatePrefs({ intervalMinutes: Math.max(5, prefs.customIntervalMinutes) });
                  } else {
                    updatePrefs({ intervalMinutes: value });
                  }
                }}
                aria-label={t("update.interval")}
              >
                <option value={0}>{t("update.intervalOff")}</option>
                <option value={5}>5 {t("update.minutes")}</option>
                <option value={15}>15 {t("update.minutes")}</option>
                <option value={30}>30 {t("update.minutes")}</option>
                <option value={60}>60 {t("update.minutes")}</option>
                <option value={360}>360 {t("update.minutes")}</option>
                <option value={-1}>{t("update.intervalCustom")}</option>
              </select>
              {customActive ? (
                <input
                  className="input input-narrow"
                  type="number"
                  min={5}
                  value={customInterval}
                  aria-label={t("update.customMinutes")}
                  onChange={(event) => setCustomInterval(event.target.value)}
                  onBlur={() => {
                    const value = Math.max(5, Number(customInterval) || 5);
                    setCustomInterval(String(value));
                    updatePrefs({ intervalMinutes: value, customIntervalMinutes: value });
                  }}
                />
              ) : null}
            </div>
          </Row>

          <Row label={t("update.checkOnStartup")}>
            <Switch
              label={t("update.checkOnStartup")}
              checked={prefs.checkOnStartup}
              onChange={(next) => updatePrefs({ checkOnStartup: next })}
            />
          </Row>
          <Row label={t("update.autoDownload")}>
            <Switch
              label={t("update.autoDownload")}
              checked={prefs.autoDownload}
              onChange={(next) => updatePrefs({ autoDownload: next })}
            />
          </Row>
          <Row label={t("update.autoApply")}>
            <Switch
              label={t("update.autoApply")}
              checked={prefs.autoApply}
              onChange={(next) => updatePrefs({ autoApply: next })}
            />
          </Row>
          <Row label={t("update.applyDelay")}>
            <Segmented
              ariaLabel={t("update.applyDelay")}
              value={prefs.applyDelayMinutes}
              onChange={(value) => updatePrefs({ applyDelayMinutes: Number(value) })}
              options={[
                { value: 0, label: "0" },
                { value: 10, label: `10 ${t("update.minutes")}` },
                { value: 30, label: `30 ${t("update.minutes")}` },
                { value: 60, label: `60 ${t("update.minutes")}` },
              ]}
            />
          </Row>
          <Row label={t("update.applyOnLaunchOnly")}>
            <Switch
              label={t("update.applyOnLaunchOnly")}
              checked={prefs.applyOnLaunchOnly}
              onChange={(next) => updatePrefs({ applyOnLaunchOnly: next })}
            />
          </Row>
          <Row label={t("update.backupKeep")}>
            <input
              className="input input-narrow"
              type="number"
              min={1}
              max={20}
              value={prefs.backupKeep}
              aria-label={t("update.backupKeep")}
              onChange={(event) => updatePrefs({ backupKeep: Math.max(1, Number(event.target.value) || 1) })}
            />
          </Row>
        </div>

        <div className="backup-block">
          <div className="backup-title">{t("update.backupList")}</div>
          {update.backups.length === 0 ? (
            <div className="muted small">{t("update.noBackups")}</div>
          ) : (
            <ul className="backup-list">
              {update.backups.map((backup) => (
                <li key={backup.version}>
                  <span className="mono">v{backup.version}</span>
                  <span className="muted">
                    {formatBytes(backup.size)} · {formatTimestamp(backup.created)}
                  </span>
                </li>
              ))}
            </ul>
          )}
        </div>
      </Card>

      <Card
        title={t("diag.logTitle")}
        actions={
          <div className="button-row">
            <Button
              size="sm"
              variant="ghost"
              onClick={async () => {
                const text = await api.logTail(logTab);
                setLogText(plain(text));
              }}
            >
              {t("common.refresh")}
            </Button>
            <Button
              size="sm"
              icon="folder"
              disabled={!data.install}
              onClick={() => run("open-logs", () => api.openPath(data.install?.logsDir ?? ""))}
            >
              {t("diag.openLogs")}
            </Button>
          </div>
        }
      >
        <div className="tabs" role="tablist" aria-label={t("diag.logTitle")}>
          {(["play", "launcher", "crash"] as const).map((tab) => (
            <button
              key={tab}
              type="button"
              role="tab"
              aria-selected={logTab === tab}
              className={`tab ${logTab === tab ? "is-active" : ""}`}
              onClick={() => setLogTab(tab)}
            >
              {tab === "play" ? t("diag.playLog") : tab === "launcher" ? t("diag.launcherLog") : t("diag.crashLog")}
            </button>
          ))}
        </div>
        <pre className="log-view" tabIndex={0} aria-label={t("diag.logTitle")}>
          {logText.trim().length > 0 ? logText : t("diag.empty")}
        </pre>
        {logError ? <Note tone="error">{logError}</Note> : null}
      </Card>

      <Modal
        open={notesOpen}
        title={t("update.notesTitle", { version: update.release?.tag ?? "" })}
        onClose={() => setNotesOpen(false)}
        width={720}
        footer={
          <Button variant="ghost" onClick={() => setNotesOpen(false)}>
            {t("common.close")}
          </Button>
        }
      >
        <div className="notes-meta">
          <Badge tone="neutral">{update.release?.tag}</Badge>
          {update.release?.cacheLabel ? (
            <Badge tone={update.release.cacheLabel === "FULL" ? "warn" : "ok"}>
              {t("update.cacheLabel")}: {update.release.cacheLabel}
            </Badge>
          ) : null}
          <span className="muted small">{formatTimestamp(Date.parse(update.release?.publishedAt ?? "") / 1000)}</span>
        </div>
        <pre className="notes-view">{update.release?.notes || "—"}</pre>
        {update.release ? (
          <div className="button-row">
            <Button icon="external" onClick={() => api.openUrl(update.release!.htmlUrl)}>
              GitHub
            </Button>
          </div>
        ) : null}
      </Modal>

      <Modal
        open={lineChangeAsk}
        title={t("update.lineChangeTitle")}
        onClose={() => setLineChangeAsk(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setLineChangeAsk(false)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="secondary"
              onClick={async () => {
                setLineChangeAsk(false);
                const next = (await run("apply", () => api.updateApply(true))) as typeof data | undefined;
                if (next) {
                  setData(next);
                  toast(t("toast.done"), "ok");
                }
              }}
            >
              {t("update.applyKeepCache")}
            </Button>
            <Button
              variant="danger"
              onClick={async () => {
                setLineChangeAsk(false);
                const next = (await run("apply", () => api.updateApply(true))) as typeof data | undefined;
                if (next) {
                  setData(next);
                  const cleared = await run("apply-cache", () => api.cacheClear(true));
                  if (cleared) setData(cleared as typeof data);
                  toast(t("update.appliedAndCleared"), "ok");
                }
              }}
            >
              {t("update.applyClearCache")}
            </Button>
          </>
        }
      >
        <p className="prose">{t("update.lineChangeBody")}</p>
      </Modal>

      <Modal
        open={calibrateOpen}
        title={t("update.calibrateTitle")}
        onClose={() => setCalibrateOpen(false)}
        width={640}
        footer={
          <Button variant="ghost" onClick={() => setCalibrateOpen(false)}>
            {t("common.close")}
          </Button>
        }
      >
        <div className="stack-tight">
          <Note tone="info">{t("update.calibrateHint")}</Note>
          <div className="muted small">
            {t("update.hash")}：<span className="mono">{update.installedHash || "—"}</span>
          </div>
          {update.recent.length === 0 ? (
            <Empty>{t("update.calibrateEmpty")}</Empty>
          ) : (
            <ul className="release-list">
              {update.recent.map((item) => (
                <li key={item.tag}>
                  <div className="release-text">
                    <div className="release-version">
                      <span className="mono">v{item.version}</span>
                      {item.prerelease ? <Badge tone="warn">{t("update.prerelease")}</Badge> : null}
                    </div>
                    <div className="muted small">{item.title || item.tag}</div>
                  </div>
                  <Button
                    size="sm"
                    disabled={busy === "calibrate"}
                    onClick={async () => {
                      const next = (await run("calibrate", () =>
                        api.calibrateVersion(item.version),
                      )) as typeof data | undefined;
                      if (next) {
                        setData(next);
                        setCalibrateOpen(false);
                        toast(t("update.calibrated", { version: `v${item.version}` }), "ok");
                      }
                    }}
                  >
                    {t("update.calibratePick")}
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </div>
      </Modal>
    </div>
  );
}

/** Where the installed version was read from, for the card hint. */
const SOURCE_KEYS: Record<string, string> = {
  "version-info": "update.sourceVersionInfo",
  manifest: "update.sourceManifest",
  record: "update.sourceRecord",
  cli: "update.sourceCli",
  config: "update.sourceConfig",
  unknown: "update.sourceUnknown",
};
