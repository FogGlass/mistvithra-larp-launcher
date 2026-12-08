import { useEffect, useState } from "react";
import { useApp } from "../lib/app-context";
import { useT } from "../i18n";
import { api } from "../lib/api";
import { pickFolder } from "../lib/dialog";
import { basename, formatBytes, formatRam, formatVram } from "../lib/format";
import { diagnose } from "../lib/diagnostics";
import type { CacheStats } from "../types";
import {
  Badge,
  Button,
  Card,
  Modal,
  Note,
  Row,
  Segmented,
  Stat,
  Switch,
} from "../components/ui";

export function Overview() {
  const { data, busy, run, updateConfig, navigate, openAdvanced, refresh, toast, requestStopGame } =
    useApp();
  const { t, lang } = useT();
  const config = data.config;
  const install = data.install;
  const hardware = data.hardware;
  const primary = hardware.primary;
  const vendor = primary?.vendor ?? "";
  const nvidia = vendor === "nvidia";
  const vram = primary?.vramMb ?? 0;

  const agility = data.components.find((item) => item.kind === "agility");
  const dlss = data.components.find((item) => item.kind === "dlss");

  const missing = install?.missing ?? [];
  const canLaunch =
    Boolean(install?.valid) && Boolean(install?.gameExePresent) && !data.gameRunning && busy !== "launch";

  const lastRun = data.lastRun;

  // The driver's own DX cache grows outside this launcher, so it is read on
  // mount instead of being shipped with every bootstrap payload.
  const [nvDx, setNvDx] = useState<CacheStats | null>(null);
  const [nvDxBusy, setNvDxBusy] = useState(false);
  const [nvDxConfirm, setNvDxConfirm] = useState(false);
  useEffect(() => {
    let alive = true;
    api
      .nvidiaCacheInfo()
      .then((stats) => {
        if (alive) setNvDx(stats);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);

  async function clearNvDx() {
    setNvDxConfirm(false);
    setNvDxBusy(true);
    try {
      const before = nvDx?.totalBytes ?? 0;
      const stats = await api.nvidiaCacheClear();
      setNvDx(stats);
      toast(t("overview.nvDxDone", { size: formatBytes(before) }), "ok");
    } catch (cause) {
      toast(String(cause), "warn");
    } finally {
      setNvDxBusy(false);
    }
  }
  const diagnosis = lastRun && lastRun.exitCode !== 0 ? diagnose(lastRun, lang) : null;

  async function launch() {
    const report = (await run("launch", () => api.launchGame())) as
      | { warning?: string }
      | undefined;
    if (report?.warning) toast(report.warning, "warn");
    await refresh();
  }

  return (
    <div className="stack">
      <div className="grid-2">
        <Card
          title={t("overview.gameTitle")}
          actions={
            <Button
              size="sm"
              onClick={async () => {
                const picked = await pickFolder(config.gameDir);
                if (picked) await updateConfig({ gameDir: picked });
              }}
            >
              {t("overview.change")}
            </Button>
          }
        >
          <dl className="kv">
            <div className="kv-row">
              <dt>{t("overview.gameName")}</dt>
              <dd>{basename(config.gameDir) || "—"}</dd>
            </div>
            <div className="kv-row">
              <dt>{t("overview.gameId")}</dt>
              <dd className="mono">{config.gameId}</dd>
            </div>
            <div className="kv-row">
              <dt>{t("overview.gamePath")}</dt>
              <dd className="mono wrap" title={config.gameDir}>
                {config.gameDir}
              </dd>
            </div>
            <div className="kv-row">
              <dt>{t("overview.installLabel")}</dt>
              <dd className="mono wrap" title={install?.path ?? ""}>
                {install ? install.path : t("dirs.installNone")}
              </dd>
            </div>
            <div className="kv-row">
              <dt>{t("overview.versionLabel")}</dt>
              <dd>
                {config.installedVersion || "—"}
                {install?.buildLabel ? (
                  <span className="muted small"> · BUILD.txt {install.buildLabel}</span>
                ) : null}
              </dd>
            </div>
          </dl>
          <div className="card-foot">
            <Button size="sm" onClick={() => api.openPath(config.gameDir)}>
              {t("overview.openGameDir")}
            </Button>
            <Button
              size="sm"
              disabled={!install}
              onClick={() => install && api.openPath(install.path)}
            >
              {t("overview.openInstallDir")}
            </Button>
          </div>
          {install && !install.gameExePresent ? (
            <Note tone="warn">{t("overview.gameMissing")}</Note>
          ) : null}
        </Card>

        <Card
          title={t("overview.hwTitle")}
          actions={
            <Button
              size="sm"
              icon="refresh"
              ariaLabel={t("common.refresh")}
              onClick={() => run("hw", () => api.refreshHardware())}
            />
          }
        >
          {primary ? (
            <>
              <div className="gpu-line">
                <span className="gpu-name">{primary.name}</span>
                <Badge tone={nvidia ? "ok" : vendor === "amd" ? "info" : "neutral"}>
                  {primary.vendor.toUpperCase()}
                </Badge>
              </div>
              <div className="stat-grid">
                <Stat label={t("overview.vram")} value={formatVram(vram)} />
                <Stat label={t("overview.driver")} value={primary.driver || "—"} />
                <Stat label={t("common.ram")} value={formatRam(hardware.ramMb)} />
                <Stat
                  label={t("common.os")}
                  value={hardware.os.replace(/\s*\(build.*$/, "").replace("Windows ", "Win ")}
                  title={hardware.os}
                />
              </div>
              <div className="muted small" title={hardware.cpu}>
                {t("common.cpu")}：{hardware.cpu || "—"}
              </div>
            </>
          ) : (
            <Note tone="warn">{t("overview.noGpu")}</Note>
          )}
          {hardware.multiGpu ? (
            <Note tone="warn">
              <strong>{t("overview.multiGpu", { count: hardware.gpus.filter((gpu) => !gpu.software).length })}</strong>
              <br />
              {t("overview.multiGpuFix")}
            </Note>
          ) : null}
          {hardware.gpus.length > 1 ? (
            <details className="disclosure">
              <summary>{t("overview.topologyTitle")}</summary>
              <ul className="gpu-list">
                {hardware.gpus.map((gpu) => (
                  <li key={gpu.name}>
                    <span>{gpu.name}</span>
                    <span className="muted">
                      {formatVram(gpu.vramMb)}
                      {gpu.software ? ` · ${t("overview.softwareGpu")}` : ""}
                    </span>
                  </li>
                ))}
              </ul>
            </details>
          ) : null}
        </Card>
      </div>

      <Card title={t("overview.badgesTitle")}>
        <div className="badge-grid">
          <div className="badge-cell">
            <div className="badge-cell-label">{t("overview.badgeShaders")}</div>
            <Badge tone={install?.shadersReady ? "ok" : "warn"} icon={install?.shadersReady ? "check" : "alert"}>
              {install?.shadersReady
                ? t("overview.badgeShadersValue", { count: install.shadersFiles })
                : t("overview.badgeShadersMissing")}
            </Badge>
          </div>
          <div className="badge-cell">
            <div className="badge-cell-label">{t("overview.badgeAgility")}</div>
            <Badge tone={agility?.ready ? "ok" : "warn"}>
              {agility?.ready ? agility.version : t("overview.badgeNotReady")}
            </Badge>
          </div>
          <div className="badge-cell">
            <div className="badge-cell-label">{t("overview.badgeHeap")}</div>
            <Badge tone={data.nv.currentMb ? "ok" : "neutral"}>
              {data.nv.currentMb
                ? t("overview.badgeHeapUnit", { value: data.nv.currentMb })
                : t("overview.nvNone")}
            </Badge>
          </div>
          <div className="badge-cell">
            <div className="badge-cell-label">{t("overview.badgeDlss")}</div>
            <Badge tone={dlss?.ready ? "ok" : "warn"}>
              {dlss?.ready ? dlss.version : t("overview.badgeNotReady")}
            </Badge>
          </div>
        </div>
      </Card>

      {nvidia ? (
        <Card
          title={t("overview.nvTitle")}
          subtitle={t("overview.nvAdmin")}
          actions={
            <Badge tone={data.nv.currentMb ? "ok" : "neutral"}>
              {data.nv.currentMb
                ? t("overview.badgeHeapUnit", { value: data.nv.currentMb })
                : t("overview.nvNone")}
            </Badge>
          }
        >
          <p className="prose">{t("overview.nvHint")}</p>
          <div className="button-row">
            <Button
              variant={data.nv.currentMb === 2048 ? "primary" : "secondary"}
              disabled={!install?.valid || busy === "nv"}
              onClick={() => run("nv", () => api.nvSet(2048), t("toast.done"))}
            >
              {t("overview.nvSet2048")}
            </Button>
            <Button
              variant={data.nv.currentMb === 1024 ? "primary" : "secondary"}
              disabled={!install?.valid || busy === "nv"}
              onClick={() => run("nv", () => api.nvSet(1024), t("toast.done"))}
            >
              {t("overview.nvSet1024")}
            </Button>
            <Button
              variant="ghost"
              disabled={!install?.valid || busy === "nv"}
              onClick={() => run("nv", () => api.nvRemove(), t("toast.done"))}
            >
              {t("overview.nvReset")}
            </Button>
          </div>

          <Row label={t("overview.nvDxTitle")} description={t("overview.nvDxHint")}>
            <div className="button-row">
              <span className="muted small">
                {nvDx
                  ? nvDx.exists
                    ? t("overview.nvDxSize", {
                        size: formatBytes(nvDx.totalBytes),
                        files: nvDx.totalFiles,
                      })
                    : t("overview.nvDxNone")
                  : "…"}
              </span>
              <Button
                size="sm"
                variant="danger"
                disabled={!nvDx?.exists || data.gameRunning || nvDxBusy}
                onClick={() => setNvDxConfirm(true)}
              >
                {t("overview.nvDxClear")}
              </Button>
            </div>
          </Row>
        </Card>
      ) : null}

      <Card title={t("overview.launchTitle")}>
        <Row
          label={t("overview.consoleTitle")}
          description={t("overview.consoleHint")}
        >
          <Segmented
            ariaLabel={t("overview.consoleTitle")}
            value={config.consolePreset}
            onChange={(value) => updateConfig({ consolePreset: value })}
            options={[
              {
                value: "auto",
                label: t("overview.consoleAuto"),
                hint: `${t("common.recommended")}：${data.recommendations.console === "series-x" ? "Series X" : "Series S"}`,
                recommended: true,
              },
              {
                value: "series-x",
                label: t("overview.consoleX"),
                recommended: data.recommendations.console === "series-x",
              },
              {
                value: "series-s",
                label: t("overview.consoleS"),
                recommended: data.recommendations.console === "series-s",
              },
            ]}
          />
        </Row>

        <Row label={t("overview.budgetTitle")} description={t("overview.budgetHint")}>
          {/* 13 steps do not fit as chips without crushing the label, so the
              budget is a select; the recommended value stays visible inside it. */}
          <select
            className="select"
            aria-label={t("overview.budgetTitle")}
            value={config.streamBudget}
            onChange={(event) => updateConfig({ streamBudget: event.target.value })}
          >
            <option value="auto">
              {t("overview.budgetAuto")}（{data.recommendations.budget}）
            </option>
            <option value="default">{t("overview.budgetUnlimited")}</option>
            {[1000, 1500, 2000, 2500, 3000, 3500, 4000, 4500, 5000, 5500, 6000].map((mb) => (
              <option key={mb} value={String(mb)}>
                {mb} MB
              </option>
            ))}
          </select>
        </Row>

        <Row label={t("overview.waitTitle")} description={t("overview.waitHint")}>
          <Segmented
            ariaLabel={t("overview.waitTitle")}
            value={config.pipelineWaitMs}
            onChange={(value) => updateConfig({ pipelineWaitMs: Number(value) })}
            options={[
              { value: 0, label: t("overview.waitOff") },
              { value: 4, label: "4 ms" },
              { value: 8, label: "8 ms", recommended: true },
              { value: 16, label: "16 ms" },
              { value: 32, label: "32 ms" },
            ]}
          />
        </Row>

        <Row label={t("overview.skipIntro")} description={t("overview.skipIntroHint")}>
          <Switch
            label={t("overview.skipIntro")}
            checked={config.skipIntro}
            onChange={(next) => updateConfig({ skipIntro: next })}
          />
        </Row>

        <Row label={t("overview.closeAfter")} description={t("overview.closeAfterHint")}>
          <Switch
            label={t("overview.closeAfter")}
            checked={config.closeAfterLaunch}
            onChange={(next) => updateConfig({ closeAfterLaunch: next })}
          />
        </Row>

        <Row label={t("common.advanced")} description={t("overview.advancedHint")}>
          <Button onClick={openAdvanced} icon="sliders">
            {t("overview.openAdvanced")}
          </Button>
        </Row>
      </Card>

      <div className="launch-dock">
        {!install ? (
          <Note tone="warn">{t("overview.blockedNoInstall")}</Note>
        ) : missing.length > 0 ? (
          <Note tone="error">{t("overview.blockedMissing", { list: missing.join("、") })}</Note>
        ) : !install.gameExePresent ? (
          <Note tone="error">{t("overview.gameMissing")}</Note>
        ) : data.update.pending ? (
          <Note tone="info">{t("overview.pendingUpdate")}</Note>
        ) : null}

        {diagnosis ? (
          <Note tone={diagnosis.severity === "error" ? "error" : "warn"}>
            <strong>{diagnosis.title}</strong>
            <button type="button" className="link" onClick={() => navigate("diagnostics")}>
              {t("nav.diagnostics")}
            </button>
          </Note>
        ) : null}

        <div className="launch-bar">
          <div className="launch-text">
            <div className="launch-status">
              {data.gameRunning ? t("overview.running") : t("overview.firstRunHint")}
            </div>
          </div>
          {data.gameRunning ? (
            <Button variant="danger" size="lg" icon="close" onClick={requestStopGame}>
              {t("overview.stopGame")}
            </Button>
          ) : (
            <Button variant="primary" size="lg" icon="play" disabled={!canLaunch} onClick={launch}>
              {busy === "launch" ? t("overview.launching") : t("overview.launchButton")}
            </Button>
          )}
        </div>
      </div>

      <Modal
        open={nvDxConfirm}
        title={t("overview.nvDxConfirmTitle")}
        onClose={() => setNvDxConfirm(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setNvDxConfirm(false)}>
              {t("common.cancel")}
            </Button>
            <Button variant="danger" onClick={clearNvDx}>
              {t("overview.nvDxClear")}
            </Button>
          </>
        }
      >
        <p className="prose">
          {t("overview.nvDxConfirmBody", {
            size: formatBytes(nvDx?.totalBytes ?? 0),
            path: nvDx?.path ?? "",
          })}
        </p>
      </Modal>
    </div>
  );
}
