import { useApp } from "../lib/app-context";
import { useT, LANGUAGES, type Lang } from "../i18n";
import { Icon } from "./ui";
import brandIcon from "../assets/brand.png";
import type { PageId } from "../App";
import type { Appearance } from "../types";

const NAV: { id: PageId; labelKey: string; icon: "grid" | "folder" | "activity"; shortcut: string }[] = [
  { id: "overview", labelKey: "nav.overview", icon: "grid", shortcut: "1" },
  { id: "directories", labelKey: "nav.directories", icon: "folder", shortcut: "2" },
  { id: "diagnostics", labelKey: "nav.diagnostics", icon: "activity", shortcut: "3" },
];

const THEMES: { id: Appearance; labelKey: string; icon: "monitor" | "moon" | "sun" }[] = [
  { id: "auto", labelKey: "appearance.auto", icon: "monitor" },
  { id: "dark", labelKey: "appearance.dark", icon: "moon" },
  { id: "light", labelKey: "appearance.light", icon: "sun" },
];

export function Sidebar({
  page,
  onNavigate,
}: {
  page: PageId;
  onNavigate: (page: PageId) => void;
}) {
  const { data, updateConfig } = useApp();
  const { t, lang } = useT();

  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-mark" aria-hidden="true">
          <img src={brandIcon} alt="" width={30} height={30} />
        </div>
        <div className="brand-text">
          <div className="brand-name">{t("app.brand")}</div>
          <div className="brand-sub">
            {t("app.vendor")} · v{data.appVersion}
          </div>
        </div>
      </div>

      <nav className="nav" aria-label={t("nav.main")}>
        {NAV.map((item) => (
          <button
            key={item.id}
            type="button"
            className={`nav-item ${page === item.id ? "is-active" : ""}`}
            aria-current={page === item.id ? "page" : undefined}
            aria-keyshortcuts={`Control+${item.shortcut}`}
            title={`${t(item.labelKey)} (Ctrl+${item.shortcut})`}
            onClick={() => onNavigate(item.id)}
          >
            <Icon name={item.icon} size={17} />
            <span>{t(item.labelKey)}</span>
          </button>
        ))}
      </nav>

      <div className="sidebar-foot">
        <div className="pref">
          <div className="pref-label" id="appearance-label">
            {t("nav.appearance")}
          </div>
          <div className="theme-switch" role="radiogroup" aria-labelledby="appearance-label">
            {THEMES.map((theme) => (
              <button
                key={theme.id}
                type="button"
                role="radio"
                aria-checked={data.config.appearance === theme.id}
                className={`theme-button ${data.config.appearance === theme.id ? "is-active" : ""}`}
                title={t(theme.labelKey)}
                aria-label={t(theme.labelKey)}
                onClick={() => updateConfig({ appearance: theme.id })}
              >
                <Icon name={theme.icon} size={15} />
              </button>
            ))}
          </div>
        </div>

        <div className="pref">
          <label className="pref-label" htmlFor="language-select">
            {t("nav.language")}
          </label>
          <select
            id="language-select"
            className="select"
            value={lang}
            onChange={(event) => updateConfig({ language: event.target.value as Lang })}
          >
            {LANGUAGES.map((item) => (
              <option key={item.id} value={item.id}>
                {item.label}
              </option>
            ))}
          </select>
        </div>
      </div>
    </aside>
  );
}
