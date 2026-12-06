import { useEffect, useMemo, useState } from "react";
import { useApp } from "../lib/app-context";
import { useT } from "../i18n";
import { api } from "../lib/api";
import { Button, Icon, Modal, Note, Segmented, Switch } from "../components/ui";
import type { EnvSpec, IniDoc, IniUpdate } from "../types";

type Tab = "env" | "options" | "settings" | "controls";

const GROUPS: { id: string; labelKey: string }[] = [
  { id: "input", labelKey: "adv.groupInput" },
  { id: "display", labelKey: "adv.groupDisplay" },
  { id: "upscaling", labelKey: "adv.groupUpscaling" },
  { id: "mods", labelKey: "adv.groupMods" },
  { id: "perf", labelKey: "adv.groupPerf" },
  { id: "diag", labelKey: "adv.groupDiag" },
];

export function Advanced({ onClose }: { onClose: () => void }) {
  const { data, busy, run, updateConfig, toast } = useApp();
  const { t, lang } = useT();
  const [tab, setTab] = useState<Tab>("env");
  const [search, setSearch] = useState("");
  const [draft, setDraft] = useState<Record<string, string>>({ ...data.config.extraEnv });

  const specs = data.envSpecs;
  const filtered = useMemo(() => {
    const needle = search.trim().toLowerCase();
    if (!needle) return specs;
    return specs.filter(
      (spec) =>
        spec.name.toLowerCase().includes(needle) ||
        spec.helpZh.toLowerCase().includes(needle) ||
        spec.helpEn.toLowerCase().includes(needle),
    );
  }, [specs, search]);

  const dirty = useMemo(() => {
    const current = data.config.extraEnv;
    const keys = new Set([...Object.keys(current), ...Object.keys(draft)]);
    for (const key of keys) {
      if ((current[key] ?? "") !== (draft[key] ?? "")) return true;
    }
    return false;
  }, [data.config.extraEnv, draft]);

  async function saveEnv() {
    const cleaned: Record<string, string> = {};
    for (const [key, value] of Object.entries(draft)) {
      if (value.trim().length > 0) cleaned[key] = value.trim();
    }
    await updateConfig({ extraEnv: cleaned });
    toast(t("adv.saved"), "ok");
  }

  return (
    <Modal
      open
      title={t("adv.title")}
      onClose={onClose}
      width={900}
      footer={
        <>
          {tab === "env" ? (
            <Button variant="ghost" onClick={() => setDraft({ ...data.config.extraEnv })} disabled={!dirty}>
              {t("common.reset")}
            </Button>
          ) : null}
          <span className="spacer" />
          <Button variant="ghost" onClick={onClose}>
            {t("common.close")}
          </Button>
          {tab === "env" ? (
            <Button variant="primary" onClick={saveEnv} disabled={!dirty || busy === "env"}>
              {t("adv.save")}
            </Button>
          ) : null}
        </>
      }
    >
      <div className="tabs" role="tablist" aria-label={t("adv.title")}>
        {([
          ["env", t("adv.tabsEnv")],
          ["options", t("adv.tabsOptions")],
          ["settings", t("adv.tabsSettings")],
          ["controls", t("adv.tabsControls")],
        ] as [Tab, string][]).map(([id, label]) => (
          <button
            key={id}
            type="button"
            role="tab"
            aria-selected={tab === id}
            className={`tab ${tab === id ? "is-active" : ""}`}
            onClick={() => setTab(id)}
          >
            {label}
          </button>
        ))}
      </div>

      {tab === "env" ? (
        <div className="adv-env">
          <div className="search-line">
            <Icon name="search" size={15} />
            <input
              className="input"
              placeholder={t("adv.search")}
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              aria-label={t("adv.search")}
              data-autofocus
            />
          </div>
          <Note tone="info">{t("adv.envHint")}</Note>

          <div className="injected">
            <div className="injected-title">{t("adv.injectedTitle")}</div>
            <div className="injected-body mono">LARP_DS_TRIGGERS=1 · LARP_PROMPTS=auto · LARP_TRAINER=1</div>
            <div className="muted small">{t("adv.injectedHint")}</div>
          </div>

          {GROUPS.map((group) => {
            const items = filtered.filter((spec) => spec.group === group.id);
            if (items.length === 0) return null;
            return (
              <section key={group.id} className="env-group">
                <h3 className="env-group-title">{t(group.labelKey)}</h3>
                {items.map((spec) => (
                  <EnvRow
                    key={spec.name}
                    spec={spec}
                    lang={lang}
                    value={draft[spec.name] ?? ""}
                    onChange={(value) =>
                      setDraft((current) => {
                        const next = { ...current };
                        if (value === "") delete next[spec.name];
                        else next[spec.name] = value;
                        return next;
                      })
                    }
                    unsetLabel={t("adv.unset")}
                  />
                ))}
              </section>
            );
          })}
          {filtered.length === 0 ? <div className="empty">{t("common.notFound")}</div> : null}
        </div>
      ) : (
        <IniEditor
          kind={tab}
          onSaved={(doc) => {
            void doc;
            toast(t("adv.saved"), "ok");
          }}
          run={run}
        />
      )}
    </Modal>
  );
}

function EnvRow({
  spec,
  lang,
  value,
  onChange,
  unsetLabel,
}: {
  spec: EnvSpec;
  lang: "zh-CN" | "en-US";
  value: string;
  onChange: (value: string) => void;
  unsetLabel: string;
}) {
  const help = lang === "zh-CN" ? spec.helpZh : spec.helpEn;
  const set = value.length > 0;
  return (
    <div className={`env-row ${set ? "is-set" : ""}`}>
      <div className="env-text">
        <div className="env-name mono">{spec.name}</div>
        <div className="env-help">{help}</div>
        <div className="env-meta">
          <span>
            {spec.kind} · default {spec.default}
          </span>
          {spec.min !== null || spec.max !== null ? (
            <span>
              {spec.min ?? ""} – {spec.max ?? ""}
            </span>
          ) : null}
        </div>
      </div>
      <div className="env-control">
        {spec.kind === "bool" ? (
          <Switch
            label={spec.name}
            checked={value === "1"}
            onChange={(next) => onChange(next ? "1" : "0")}
          />
        ) : spec.kind === "enum" && spec.values.length <= 3 ? (
          <Segmented
            ariaLabel={spec.name}
            value={value || ""}
            onChange={(next) => onChange(String(next))}
            options={[
              { value: "", label: unsetLabel },
              ...spec.values.map((item) => ({ value: item, label: item })),
            ]}
          />
        ) : spec.kind === "enum" ? (
          <select
            className="select"
            value={value}
            aria-label={spec.name}
            onChange={(event) => onChange(event.target.value)}
          >
            <option value="">{unsetLabel}</option>
            {spec.values.map((item) => (
              <option key={item} value={item}>
                {item}
              </option>
            ))}
          </select>
        ) : spec.kind === "number" ? (
          <input
            className="input input-narrow"
            type="number"
            value={value}
            min={spec.min ?? undefined}
            max={spec.max ?? undefined}
            aria-label={spec.name}
            placeholder={spec.default}
            onChange={(event) => onChange(event.target.value)}
          />
        ) : (
          <input
            className="input"
            value={value}
            aria-label={spec.name}
            placeholder={spec.default}
            spellCheck={false}
            onChange={(event) => onChange(event.target.value)}
          />
        )}
        <Button
          size="sm"
          variant="ghost"
          icon="close"
          ariaLabel={`${spec.name} ${unsetLabel}`}
          disabled={!set}
          onClick={() => onChange("")}
        />
      </div>
    </div>
  );
}

const INI_KIND: Record<Exclude<Tab, "env">, "options" | "settings" | "controls"> = {
  options: "options",
  settings: "settings",
  controls: "controls",
};

function IniEditor({
  kind,
  onSaved,
  run,
}: {
  kind: Exclude<Tab, "env">;
  onSaved: (doc: IniDoc) => void;
  run: (key: string, fn: () => Promise<unknown>, success?: string) => Promise<unknown>;
}) {
  const { t } = useT();
  const [doc, setDoc] = useState<IniDoc | null>(null);
  const [rows, setRows] = useState<IniUpdate[]>([]);
  const [error, setError] = useState("");

  useEffect(() => {
    let alive = true;
    api
      .readIni(INI_KIND[kind])
      .then((next) => {
        if (!alive) return;
        setDoc(next);
        setRows(next.entries.map((entry) => ({ ...entry })));
      })
      .catch((cause) => setError(String(cause)));
    return () => {
      alive = false;
    };
  }, [kind]);

  const hint =
    kind === "options" ? t("adv.optionsHint") : kind === "settings" ? t("adv.settingsHint") : t("adv.controlsHint");

  async function save() {
    const result = (await run(`ini-${kind}`, () => api.writeIni(INI_KIND[kind], rows))) as
      | IniDoc
      | undefined;
    if (result) {
      setDoc(result);
      setRows(result.entries.map((entry) => ({ ...entry })));
      onSaved(result);
    }
  }

  return (
    <div className="adv-ini">
      <Note tone="info">{hint}</Note>
      {error ? <Note tone="error">{error}</Note> : null}
      {doc ? (
        <>
          <div className="ini-path mono">{doc.path}</div>
          {!doc.exists ? <Note tone="warn">{t("adv.noFile")}</Note> : null}
          <div className="ini-table" role="table" aria-label={t("adv.key")}>
            <div className="ini-head" role="row">
              <span role="columnheader">{t("adv.key")}</span>
              <span role="columnheader">{t("adv.value")}</span>
            </div>
            {rows.map((row, index) => (
              <div className="ini-row" role="row" key={`${row.section}-${row.key}-${index}`}>
                <span className="ini-key mono" role="cell" title={row.section ? `[${row.section}]` : undefined}>
                  {row.section ? `[${row.section}] ` : ""}
                  {row.key}
                </span>
                <span role="cell">
                  <input
                    className="input"
                    value={row.value}
                    aria-label={row.key}
                    onChange={(event) =>
                      setRows((current) =>
                        current.map((item, position) =>
                          position === index ? { ...item, value: event.target.value } : item,
                        ),
                      )
                    }
                  />
                </span>
              </div>
            ))}
            {rows.length === 0 ? <div className="empty">{t("common.empty")}</div> : null}
          </div>
          <div className="button-row">
            <Button
              variant="primary"
              onClick={save}
              disabled={rows.length === 0}
            >
              {t("adv.save")}
            </Button>
            <span className="muted small">{t("adv.keys", { count: rows.length })}</span>
          </div>
          {doc.text ? (
            <details className="disclosure">
              <summary>{t("adv.raw")}</summary>
              <pre className="log-view small">{doc.text}</pre>
            </details>
          ) : null}
        </>
      ) : (
        <div className="empty">{t("common.loading")}</div>
      )}
    </div>
  );
}
