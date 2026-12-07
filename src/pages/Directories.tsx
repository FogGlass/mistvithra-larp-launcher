import { useEffect, useState } from "react";
import { useApp } from "../lib/app-context";
import { useT } from "../i18n";
import { api } from "../lib/api";
import { pickFolder } from "../lib/dialog";
import { basename, formatBytes, formatNumber, shortenPath } from "../lib/format";
import {
  Badge,
  Button,
  Card,
  Empty,
  Modal,
  Note,
  Row,
  Stat,
  Switch,
} from "../components/ui";
import type { MigrateOutcome, SpaceInfo } from "../types";

type DirKind = "data" | "cache";

/** Where a user gets the LARPCITY runtime this launcher drives. */
const LARPCITY_RELEASES = "https://github.com/larpcity/larp/releases";
const LARPCITY_CODEBERG = "https://codeberg.org/larpcity/larp/releases";
const LARPCITY_DOCS = "https://github.com/larpcity/larp/tree/main/docs";

export function Directories() {
  const { data, busy, run, setData, refresh, toast } = useApp();
  const { t } = useT();
  const config = data.config;
  const install = data.install;

  const [pending, setPending] = useState<{ kind: DirKind; path: string; space: SpaceInfo } | null>(null);
  const [migration, setMigration] = useState<MigrateOutcome | null>(null);
  const [deleteOld, setDeleteOld] = useState(false);
  const [cacheConfirm, setCacheConfirm] = useState(false);
  const [probe, setProbe] = useState("");

  useEffect(() => {
    let alive = true;
    api
      .probeLarpConfig()
      .then((text) => {
        if (alive) setProbe(text);
      })
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, [install?.dataDir, install?.cacheDir, install?.path]);

  const running = data.gameRunning;

  async function openFolder(path: string) {
    await run("open", () => api.openPath(path));
  }

  async function changeDirectory(kind: DirKind) {
    if (running) {
      toast(t("dirs.blockedRunning"), "warn");
      return;
    }
    const current = kind === "data" ? install?.dataDir : install?.cacheDir;
    const picked = await pickFolder(current);
    if (!picked) return;
    try {
      const space = await api.spaceInfo(picked);
      if (!space.ntfsOk) {
        toast(t("dirs.migrateNotNtfs", { message: space.message }), "error");
        return;
      }
      setPending({ kind, path: picked, space });
    } catch (cause) {
      toast(String(cause), "error");
    }
  }

  async function applyMove(migrate: boolean) {
    if (!pending) return;
    const { kind, path } = pending;
    const result = (await run(kind, () =>
      kind === "data" ? api.moveDataDir(path, migrate) : api.moveCacheDir(path, migrate),
    )) as MigrateOutcome | undefined;
    setPending(null);
    if (!result) return;
    setMigration(result);
    setDeleteOld(false);
    await refresh();
    toast(result.message, "ok");
  }

  async function resetDirectory(kind: DirKind) {
    if (running) {
      toast(t("dirs.blockedRunning"), "warn");
      return;
    }
    const next = await run(`reset-${kind}`, () => api.resetDir(kind));
    if (next) {
      setData(next as typeof data);
      toast(t("toast.done"), "ok");
    }
  }

  async function clearCache(full: boolean) {
    setCacheConfirm(false);
    const next = await run("cache", () => api.cacheClear(full));
    if (next) {
      setData(next as typeof data);
      toast(t("dirs.cacheDone"), "ok");
    }
  }

  async function deleteOldDirectory() {
    if (!migration) return;
    const next = await run("delete-old", () => api.deleteOldDir(migration.oldDir));
    if (next) {
      setData(next as typeof data);
      setMigration(null);
      toast(t("dirs.migrateDeleted"), "ok");
    }
  }

  async function chooseInstall(path: string) {
    const next = (await run("install", () => api.chooseInstall(path))) as typeof data | undefined;
    if (next) {
      setData(next);
      toast(t("toast.saved"), "ok");
    }
  }

  async function installFromPackage() {
    const target = await pickFolder(config.scanRoot || config.gameDir);
    if (!target) return;
    const next = (await run("install-package", () =>
      api.installLocalPackage(data.localPackage, target),
    )) as typeof data | undefined;
    if (next) {
      setData(next);
      toast(t("toast.done"), "ok");
    }
  }

  return (
    <div className="stack">
      <Card
        title={t("dirs.installTitle")}
        subtitle={t("dirs.installScan", { count: data.installs.length })}
        actions={
          <div className="button-row">
            <Button
              size="sm"
              icon="download"
              onClick={() => api.openUrl(LARPCITY_RELEASES)}
              title={t("dirs.installGetHint")}
            >
              {t("dirs.installGet")}
            </Button>
            <Button size="sm" icon="refresh" onClick={() => run("scan", () => refresh())}>
              {t("dirs.installRescan")}
            </Button>
          </div>
        }
      >
        <Row label={t("dirs.installScanRoot")} stacked>
          <div className="inline-mono">{data.scanRoot}</div>
        </Row>
        {data.installs.length === 0 ? (
          <Empty>
            <div>{t("dirs.installNone")}</div>
            <div className="muted small">{t("dirs.installGetHint")}</div>
            <div className="button-row empty-actions">
              <Button size="sm" variant="primary" icon="external" onClick={() => api.openUrl(LARPCITY_RELEASES)}>
                {t("dirs.installGetGithub")}
              </Button>
              <Button size="sm" onClick={() => api.openUrl(LARPCITY_CODEBERG)}>
                {t("dirs.installGetCodeberg")}
              </Button>
              <Button size="sm" variant="ghost" onClick={() => api.openUrl(LARPCITY_DOCS)}>
                {t("dirs.installGetDocs")}
              </Button>
            </div>
          </Empty>
        ) : (
          <ul className="install-list">
            {data.installs.map((candidate) => {
              const active = candidate.path === install?.path;
              return (
                <li key={candidate.path} className={`install-item ${active ? "is-active" : ""}`}>
                  <div className="install-main">
                    <div className="install-name">
                      {candidate.name}
                      {active ? <Badge tone="ok">{t("dirs.installCurrent")}</Badge> : null}
                      {candidate.valid ? null : (
                        <Badge tone="warn">{t("dirs.installMissing", { list: candidate.missing.join("、") })}</Badge>
                      )}
                    </div>
                    <div className="install-path mono" title={candidate.path}>
                      {shortenPath(candidate.path, 74)}
                    </div>
                    <div className="install-meta">
                      {candidate.version ? (
                        <span>
                          {t("dirs.installBuildLabel")}: {candidate.version}
                        </span>
                      ) : null}
                      {candidate.hasData ? <span>data\</span> : null}
                      {candidate.hasCache ? <span>cache\</span> : null}
                    </div>
                  </div>
                  <div className="install-actions">
                    <Button size="sm" onClick={() => openFolder(candidate.path)}>
                      {t("dirs.open")}
                    </Button>
                    <Button
                      size="sm"
                      variant={active ? "ghost" : "primary"}
                      disabled={active || busy === "install" || !candidate.valid}
                      title={candidate.valid ? undefined : t("dirs.installMissing", { list: candidate.missing.join("、") })}
                      onClick={() => chooseInstall(candidate.path)}
                    >
                      {active ? t("dirs.installCurrent") : t("dirs.installChoose")}
                    </Button>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
        <div className="button-row">
          <Button
            size="sm"
            onClick={async () => {
              const picked = await pickFolder(config.scanRoot);
              if (picked) await chooseInstall(picked);
            }}
          >
            {t("dirs.installManual")}
          </Button>
          <div className="spacer" />
          <div className="muted small">
            {t("dirs.installLocal")}：
            {data.localPackage ? basename(data.localPackage) : t("dirs.installLocalNone")}
          </div>
          <Button size="sm" disabled={!data.localPackage} onClick={installFromPackage}>
            {t("dirs.installFromPackage")}
          </Button>
        </div>
      </Card>

      <Card title={t("dirs.title")}>
        <div className="folder-row">
          <div className="folder-text">
            <div className="folder-label">{t("dirs.game")}</div>
            <div className="folder-path mono" title={config.gameDir}>
              {config.gameDir}
            </div>
          </div>
          <div className="folder-actions">
            <Button size="sm" onClick={() => openFolder(config.gameDir)}>
              {t("dirs.open")}
            </Button>
            <Button
              size="sm"
              onClick={async () => {
                const picked = await pickFolder(config.gameDir);
                if (!picked) return;
                const next = await run("game-dir", () => api.setGameDir(picked));
                if (next) setData(next as typeof data);
              }}
            >
              {t("dirs.browse")}
            </Button>
          </div>
        </div>

        <div className="folder-row">
          <div className="folder-text">
            <div className="folder-label">
              {t("dirs.data")}
              {install?.dataCustom ? <Badge tone="info">{t("common.custom")}</Badge> : null}
            </div>
            <div className="folder-path mono" title={install?.dataDir}>
              {install?.dataDir ?? "—"}
            </div>
            <div className="folder-meta">
              {install?.dataCustom
                ? t("dirs.customHint")
                : `${t("dirs.defaultHint")} · ${install?.defaultDataDir ?? ""}`}
              {" · "}
              {install && install.savesFiles > 0
                ? t("dirs.savesSummary", {
                    files: formatNumber(install.savesFiles),
                    size: formatBytes(install.savesBytes),
                  })
                : t("dirs.savesNotCreated")}
            </div>
          </div>
          <div className="folder-actions">
            <Button size="sm" disabled={!install} onClick={() => install && openFolder(install.dataDir)}>
              {t("dirs.open")}
            </Button>
            <Button size="sm" disabled={running} onClick={() => changeDirectory("data")}>
              {t("dirs.browse")}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={running || !install?.dataCustom}
              onClick={() => resetDirectory("data")}
            >
              {t("dirs.reset")}
            </Button>
          </div>
        </div>

        <div className="folder-row">
          <div className="folder-text">
            <div className="folder-label">
              {t("dirs.cache")}
              {install?.cacheCustom ? <Badge tone="info">{t("common.custom")}</Badge> : null}
            </div>
            <div className="folder-path mono" title={install?.cacheDir}>
              {install?.cacheDir ?? "—"}
            </div>
            <div className="folder-meta">
              {install?.cacheCustom
                ? t("dirs.customHint")
                : `${t("dirs.defaultHint")} · ${install?.defaultCacheDir ?? ""}`}
            </div>
          </div>
          <div className="folder-actions">
            <Button size="sm" disabled={!install} onClick={() => install && openFolder(install.cacheDir)}>
              {t("dirs.open")}
            </Button>
            <Button size="sm" disabled={running} onClick={() => changeDirectory("cache")}>
              {t("dirs.browse")}
            </Button>
            <Button
              size="sm"
              variant="ghost"
              disabled={running || !install?.cacheCustom}
              onClick={() => resetDirectory("cache")}
            >
              {t("dirs.reset")}
            </Button>
          </div>
        </div>
        {running ? <Note tone="warn">{t("dirs.blockedRunning")}</Note> : null}
      </Card>

      <Card
        title={t("dirs.larpProbe")}
        subtitle={t("dirs.larpProbeHint")}
        actions={
          <Button
            size="sm"
            icon="refresh"
            ariaLabel={t("common.refresh")}
            onClick={() =>
              run("probe", async () => {
                const text = await api.probeLarpConfig();
                setProbe(text);
              })
            }
          />
        }
      >
        <pre className="log-view" tabIndex={0} aria-label={t("dirs.larpProbe")}>
          {probe.trim().length > 0 ? probe : t("common.loading")}
        </pre>
      </Card>

      <Card
        title={t("dirs.cacheTitle")}
        actions={
          <div className="button-row">
            <Button
              size="sm"
              disabled={running || busy === "cache"}
              onClick={() => clearCache(false)}
            >
              {t("dirs.cacheClean")}
            </Button>
            <Button
              size="sm"
              variant="danger"
              disabled={running || busy === "cache"}
              onClick={() => setCacheConfirm(true)}
            >
              {t("dirs.cacheClearAll")}
            </Button>
          </div>
        }
      >
        <div className="stat-grid">
          <Stat
            label={t("dirs.cacheClearable")}
            value={formatBytes(data.cache.clearableBytes)}
            hint={t("dirs.cacheFiles", { count: formatNumber(data.cache.totalFiles - data.cache.pipelineFiles) })}
          />
          <Stat
            label={t("dirs.cachePipelines")}
            value={formatBytes(data.cache.pipelineBytes)}
            hint={t("dirs.cacheFiles", { count: formatNumber(data.cache.pipelineFiles) })}
          />
          <Stat
            label={t("dirs.cacheTotal")}
            value={formatBytes(data.cache.totalBytes)}
            hint={t("dirs.cacheFiles", { count: formatNumber(data.cache.totalFiles) })}
          />
        </div>
        {running ? <Note tone="warn">{t("dirs.cacheDisabled")}</Note> : null}
      </Card>

      <Card title={t("dirs.compTitle")} subtitle={t("dirs.compHint")}>
        <div className="component-list">
          {data.components.map((component) => (
            <div key={component.kind} className="component">
              <div className="component-head">
                <div>
                  <div className="component-title">
                    {component.title}
                    <Badge tone={component.ready && component.verified ? "ok" : component.ready ? "warn" : "neutral"}>
                      {component.ready ? t("dirs.compReady") : t("dirs.compMissing")}
                    </Badge>
                    {component.ready ? (
                      <Badge tone={component.verified ? "ok" : "error"}>
                        {component.verified ? t("dirs.compVerified") : t("dirs.compInvalid")}
                      </Badge>
                    ) : null}
                  </div>
                  <div className="component-meta">
                    <span>
                      {t("dirs.compVersion")}: {component.version || "—"}
                    </span>
                    <span>
                      {t("dirs.compPinned")}: {component.pinned}
                    </span>
                    <span>{t("dirs.compLicense")}: {component.license}</span>
                  </div>
                  <div className="component-dir mono" title={component.dir}>
                    {t("dirs.compFolder")}: {shortenPath(component.dir, 68)}
                  </div>
                </div>
                <div className="component-actions">
                  <Button
                    size="sm"
                    variant="primary"
                    disabled={busy === `component-${component.kind}`}
                    onClick={() =>
                      run(`component-${component.kind}`, async () => {
                        const next = await api.componentInstall(component.kind);
                        setData(next);
                      })
                    }
                  >
                    {busy === `component-${component.kind}`
                      ? t("dirs.compDownloading")
                      : t("dirs.compDownload")}
                  </Button>
                  <Button
                    size="sm"
                    onClick={async () => {
                      const picked = await pickFolder(component.dir);
                      if (!picked) return;
                      const next = await run(`component-dir-${component.kind}`, () =>
                        api.componentFromDir(component.kind, picked),
                      );
                      if (next) setData(next as typeof data);
                    }}
                  >
                    {t("dirs.compManual")}
                  </Button>
                  {component.custom ? (
                    <Button
                      size="sm"
                      variant="ghost"
                      onClick={() =>
                        run(`component-reset-${component.kind}`, async () => {
                          const next = await api.componentSetDir(component.kind, "");
                          setData(next);
                        })
                      }
                    >
                      {t("dirs.compResetDir")}
                    </Button>
                  ) : null}
                  <Button size="sm" variant="ghost" onClick={() => api.openUrl(component.page)}>
                    {t("dirs.compSource")}
                  </Button>
                </div>
              </div>
              <ul className="component-files">
                {component.files.map((file) => (
                  <li key={file.name}>
                    <span className="mono">{file.name}</span>
                    <span className="muted">
                      {file.present ? formatBytes(file.size) : t("dirs.compMissing")}
                      {file.present ? ` · ${file.signed ? t("dirs.compVerified") : t("dirs.compInvalid")}` : ""}
                      {file.present && file.signer ? ` · ${file.signer}` : ""}
                    </span>
                  </li>
                ))}
              </ul>
            </div>
          ))}
        </div>
        <div className="muted small">{t("dirs.compDownloadHint")}</div>
      </Card>

      {migration ? (
        <Card title={t("dirs.migrateTarget")}>
          <p className="prose">
            {migration.verified
              ? t("dirs.migrateDone", {
                  files: formatNumber(migration.copiedFiles),
                  size: formatBytes(migration.copiedBytes),
                })
              : migration.message}
          </p>
          {migration.canDeleteOld ? (
            <Row label={t("dirs.migrateDeleteOld")} description={t("dirs.migrateDeleteOldHint")}>
              <div className="button-row">
                <Switch
                  label={t("dirs.migrateDeleteOld")}
                  checked={deleteOld}
                  onChange={setDeleteOld}
                />
                <Button
                  variant="danger"
                  size="sm"
                  disabled={!deleteOld || busy === "delete-old"}
                  onClick={deleteOldDirectory}
                >
                  {t("dirs.migrateDeleteOld")}
                </Button>
              </div>
            </Row>
          ) : null}
        </Card>
      ) : null}

      <Modal
        open={Boolean(pending)}
        title={t("dirs.migrateAskTitle")}
        onClose={() => setPending(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setPending(null)}>
              {t("common.cancel")}
            </Button>
            <Button onClick={() => applyMove(false)}>{t("dirs.migrateNo")}</Button>
            <Button variant="primary" onClick={() => applyMove(true)}>
              {t("dirs.migrateYes")}
            </Button>
          </>
        }
      >
        {pending ? (
          <div className="stack-tight">
            <p className="prose">
              {t("dirs.migrateAskBody", {
                from: pending.kind === "data" ? install?.dataDir ?? "" : install?.cacheDir ?? "",
                to: pending.path,
              })}
            </p>
            <dl className="kv">
              <div className="kv-row">
                <dt>{t("dirs.migrateTarget")}</dt>
                <dd className="mono wrap">{pending.path}</dd>
              </div>
              <div className="kv-row">
                <dt>{t("common.size")}</dt>
                <dd>
                  {t("dirs.migrateSpace", {
                    free: formatBytes(pending.space.freeBytes),
                    total: formatBytes(pending.space.totalBytes),
                  })}
                </dd>
              </div>
              <div className="kv-row">
                <dt>{t("common.status")}</dt>
                <dd>
                  {pending.space.filesystem} · {pending.space.kind}
                </dd>
              </div>
            </dl>
            {install ? (
              <Note tone={pending.space.freeBytes > data.cache.totalBytes ? "info" : "warn"}>
                {pending.kind === "data"
                  ? t("dirs.savesSummary", {
                      files: formatNumber(install.savesFiles),
                      size: formatBytes(install.savesBytes),
                    })
                  : `${t("dirs.cacheTotal")}: ${formatBytes(data.cache.totalBytes)}`}
              </Note>
            ) : null}
          </div>
        ) : null}
      </Modal>

      <Modal
        open={cacheConfirm}
        title={t("dirs.cacheConfirmTitle")}
        onClose={() => setCacheConfirm(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setCacheConfirm(false)}>
              {t("common.cancel")}
            </Button>
            <Button variant="danger" onClick={() => clearCache(true)}>
              {t("dirs.cacheClearAll")}
            </Button>
          </>
        }
      >
        <p className="prose">{t("dirs.cacheConfirmBody", { path: data.cache.path })}</p>
      </Modal>
    </div>
  );
}
