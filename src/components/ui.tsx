import {
  useEffect,
  useId,
  useRef,
  type CSSProperties,
  type ReactNode,
} from "react";

/* ------------------------------------------------------------------ icons */

type IconName =
  | "play"
  | "grid"
  | "folder"
  | "activity"
  | "sun"
  | "moon"
  | "monitor"
  | "chevron"
  | "check"
  | "close"
  | "alert"
  | "download"
  | "refresh"
  | "external"
  | "sliders"
  | "cpu"
  | "shield"
  | "drive"
  | "terminal"
  | "trash"
  | "undo"
  | "clock"
  | "info"
  | "sparkle"
  | "search"
  | "plus";

const ICONS: Record<IconName, { d: string; fill?: boolean }> = {
  play: { d: "M8 5.5v13l11-6.5z", fill: true },
  grid: { d: "M4 4h7v7H4zM13 4h7v7h-7zM4 13h7v7H4zM13 13h7v7h-7z" },
  folder: { d: "M3.5 7.5A2 2 0 0 1 5.5 5.5h3l2 2h7a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2z" },
  activity: { d: "M3 12h4l2.5-7 4 14L16 12h5" },
  sun: { d: "M12 4v2M12 18v2M4 12h2M18 12h2M6.3 6.3l1.4 1.4M16.3 16.3l1.4 1.4M17.7 6.3l-1.4 1.4M7.7 16.3l-1.4 1.4M12 8.5a3.5 3.5 0 1 1 0 7 3.5 3.5 0 0 1 0-7z" },
  moon: { d: "M20 14.5A8 8 0 0 1 9.5 4a8.2 8.2 0 1 0 10.5 10.5z" },
  monitor: { d: "M3.5 5.5h17v10h-17zM9 19h6M12 15.5V19" },
  chevron: { d: "M9 5l7 7-7 7" },
  check: { d: "M4.5 12.5l5 5 10-11" },
  close: { d: "M6 6l12 12M18 6L6 18" },
  alert: { d: "M12 4.5 21 20H3zM12 10v4M12 17v.5" },
  download: { d: "M12 4v11M7.5 10.5 12 15l4.5-4.5M4.5 19.5h15" },
  refresh: { d: "M20 12a8 8 0 1 1-2.4-5.7M20 4.5V10h-5.5" },
  external: { d: "M14 4.5h5.5V10M19 5l-7.5 7.5M17 14v5.5H4.5V7H10" },
  sliders: { d: "M4 7h9M17 7h3M4 12h3M11 12h9M4 17h9M17 17h3M13 4.5v5M7 9.5v5M13 14.5v5" },
  cpu: { d: "M7.5 7.5h9v9h-9zM10.5 10.5h3v3h-3zM9 4v3.5M15 4v3.5M9 16.5V20M15 16.5V20M4 9h3.5M4 15h3.5M16.5 9H20M16.5 15H20" },
  shield: { d: "M12 3.5 20 6v6c0 4.5-3.2 7.4-8 9-4.8-1.6-8-4.5-8-9V6z" },
  drive: { d: "M4 14.5h16M6.5 18h11a2.5 2.5 0 0 0 2.5-2.5V9a2.5 2.5 0 0 0-2.5-2.5h-11A2.5 2.5 0 0 0 4 9v6.5A2.5 2.5 0 0 0 6.5 18zM7.5 14.5v.5M11 14.5v.5" },
  terminal: { d: "M4.5 5.5h15v13h-15zM8 10l2.5 2.5L8 15M13 15h4" },
  trash: { d: "M4.5 7h15M9 7V5h6v2M6.5 7l1 13h9l1-13M10 11v5M14 11v5" },
  undo: { d: "M8 8H4V4M4.6 8.2a8 8 0 1 1-1 6.8" },
  clock: { d: "M12 4a8 8 0 1 1 0 16 8 8 0 0 1 0-16zM12 8v4.5l3 2" },
  info: { d: "M12 4a8 8 0 1 1 0 16 8 8 0 0 1 0-16zM12 11v5M12 8v.5" },
  sparkle: { d: "M12 3.5 13.8 9l5.7 1.8-5.7 1.8L12 18l-1.8-5.4L4.5 10.8 10.2 9z" },
  search: { d: "M10.5 4.5a6 6 0 1 1 0 12 6 6 0 0 1 0-12zM15 15l4.5 4.5" },
  plus: { d: "M12 5v14M5 12h14" },
};

export function Icon({
  name,
  size = 18,
  className,
  style,
}: {
  name: IconName;
  size?: number;
  className?: string;
  style?: CSSProperties;
}) {
  const icon = ICONS[name];
  return (
    <svg
      aria-hidden="true"
      focusable="false"
      className={className}
      width={size}
      height={size}
      viewBox="0 0 24 24"
      style={style}
      fill={icon.fill ? "currentColor" : "none"}
      stroke={icon.fill ? "none" : "currentColor"}
      strokeWidth={1.7}
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d={icon.d} />
    </svg>
  );
}

/* ---------------------------------------------------------------- buttons */

type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";

export function Button({
  children,
  onClick,
  variant = "secondary",
  disabled,
  size = "md",
  icon,
  title,
  type = "button",
  ariaLabel,
}: {
  children?: ReactNode;
  onClick?: () => void;
  variant?: ButtonVariant;
  disabled?: boolean;
  size?: "sm" | "md" | "lg";
  icon?: IconName;
  title?: string;
  type?: "button" | "submit";
  ariaLabel?: string;
}) {
  return (
    <button
      type={type}
      className={`btn btn-${variant} btn-${size}`}
      onClick={onClick}
      disabled={disabled}
      title={title}
      aria-label={ariaLabel}
    >
      {icon ? <Icon name={icon} size={size === "sm" ? 14 : 16} /> : null}
      {children ? <span>{children}</span> : null}
    </button>
  );
}

/* ------------------------------------------------------------------ cards */

export function Card({
  title,
  subtitle,
  actions,
  children,
  tone = "default",
  as: Tag = "section",
}: {
  title?: ReactNode;
  subtitle?: ReactNode;
  actions?: ReactNode;
  children: ReactNode;
  tone?: "default" | "plain";
  as?: "section" | "div";
}) {
  return (
    <Tag className={`card ${tone === "plain" ? "card-plain" : ""}`}>
      {title || actions ? (
        <header className="card-head">
          <div className="card-heading">
            {title ? <h2 className="card-title">{title}</h2> : null}
            {subtitle ? <p className="card-subtitle">{subtitle}</p> : null}
          </div>
          {actions ? <div className="card-actions">{actions}</div> : null}
        </header>
      ) : null}
      <div className="card-body">{children}</div>
    </Tag>
  );
}

export function Row({
  label,
  description,
  children,
  stacked,
  htmlFor,
}: {
  label: ReactNode;
  description?: ReactNode;
  children?: ReactNode;
  stacked?: boolean;
  htmlFor?: string;
}) {
  return (
    <div className={`row ${stacked ? "row-stacked" : ""}`}>
      <div className="row-text">
        {htmlFor ? (
          <label className="row-label" htmlFor={htmlFor}>
            {label}
          </label>
        ) : (
          <div className="row-label">{label}</div>
        )}
        {description ? <div className="row-desc">{description}</div> : null}
      </div>
      {children ? <div className="row-control">{children}</div> : null}
    </div>
  );
}

/* ----------------------------------------------------------------- switch */

export function Switch({
  checked,
  onChange,
  disabled,
  label,
  describedBy,
}: {
  checked: boolean;
  onChange: (next: boolean) => void;
  disabled?: boolean;
  label: string;
  describedBy?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      aria-describedby={describedBy}
      className={`switch ${checked ? "is-on" : ""}`}
      disabled={disabled}
      onClick={() => onChange(!checked)}
    >
      <span className="switch-thumb" />
    </button>
  );
}

/* -------------------------------------------------------------- segmented */

export interface SegmentOption<T extends string | number> {
  value: T;
  label: string;
  hint?: string;
  recommended?: boolean;
}

export function Segmented<T extends string | number>({
  options,
  value,
  onChange,
  ariaLabel,
  disabled,
}: {
  options: SegmentOption<T>[];
  value: T;
  onChange: (next: T) => void;
  ariaLabel: string;
  disabled?: boolean;
}) {
  return (
    <div className="segmented" role="radiogroup" aria-label={ariaLabel}>
      {options.map((option) => {
        const selected = option.value === value;
        return (
          <button
            key={String(option.value)}
            type="button"
            role="radio"
            aria-checked={selected}
            className={`segment ${selected ? "is-selected" : ""}`}
            disabled={disabled}
            title={option.hint}
            onClick={() => onChange(option.value)}
          >
            {option.label}
            {option.recommended ? <span className="segment-dot" aria-hidden="true" /> : null}
          </button>
        );
      })}
    </div>
  );
}

/* ----------------------------------------------------------------- badges */

export function Badge({
  children,
  tone = "neutral",
  icon,
}: {
  children: ReactNode;
  tone?: "neutral" | "ok" | "warn" | "error" | "info";
  icon?: IconName;
}) {
  return (
    <span className={`badge badge-${tone}`}>
      {icon ? <Icon name={icon} size={13} /> : null}
      <span>{children}</span>
    </span>
  );
}

export function Stat({
  label,
  value,
  hint,
  tone,
  title,
}: {
  label: string;
  value: ReactNode;
  hint?: ReactNode;
  tone?: "ok" | "warn" | "error";
  title?: string;
}) {
  return (
    <div className="stat" title={title}>
      <div className="stat-label">{label}</div>
      <div className={`stat-value ${tone ? `stat-${tone}` : ""}`}>{value}</div>
      {hint ? <div className="stat-hint">{hint}</div> : null}
    </div>
  );
}

/* ------------------------------------------------------------------ input */

export function TextField({
  label,
  value,
  onChange,
  placeholder,
  onBrowse,
  browseLabel = "浏览…",
  disabled,
  mono,
  hint,
}: {
  label: string;
  value: string;
  onChange?: (next: string) => void;
  placeholder?: string;
  onBrowse?: () => void;
  browseLabel?: string;
  disabled?: boolean;
  mono?: boolean;
  hint?: ReactNode;
}) {
  const id = useId();
  return (
    <div className="field">
      <label className="field-label" htmlFor={id}>
        {label}
      </label>
      <div className="field-line">
        <input
          id={id}
          className={`input ${mono ? "input-mono" : ""}`}
          value={value}
          placeholder={placeholder}
          disabled={disabled}
          readOnly={!onChange}
          spellCheck={false}
          onChange={(event) => onChange?.(event.target.value)}
        />
        {onBrowse ? (
          <Button onClick={onBrowse} disabled={disabled} size="sm">
            {browseLabel}
          </Button>
        ) : null}
      </div>
      {hint ? <div className="field-hint">{hint}</div> : null}
    </div>
  );
}

/* ------------------------------------------------------------------ modal */

export function Modal({
  open,
  title,
  children,
  onClose,
  footer,
  width = 560,
}: {
  open: boolean;
  title: string;
  children: ReactNode;
  onClose: () => void;
  footer?: ReactNode;
  width?: number;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const restoreTo = useRef<HTMLElement | null>(null);

  useEffect(() => {
    if (!open) return;
    restoreTo.current = document.activeElement as HTMLElement | null;
    const node = ref.current;
    const preferred = node?.querySelector<HTMLElement>("[data-autofocus]");
    const focusable =
      preferred ??
      node?.querySelector<HTMLElement>(
        "button, [href], input, select, textarea, [tabindex]:not([tabindex='-1'])",
      );
    focusable?.focus();

    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
      }
      if (event.key !== "Tab" || !node) return;
      const items = Array.from(
        node.querySelectorAll<HTMLElement>(
          "button:not([disabled]), [href], input:not([disabled]), select, textarea, [tabindex]:not([tabindex='-1'])",
        ),
      ).filter((element) => element.offsetParent !== null);
      if (items.length === 0) return;
      const first = items[0];
      const last = items[items.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    };
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("keydown", onKey, true);
      restoreTo.current?.focus();
    };
  }, [open, onClose]);

  if (!open) return null;
  return (
    <div className="modal-backdrop" onMouseDown={(event) => event.target === event.currentTarget && onClose()}>
      <div
        className="modal"
        role="dialog"
        aria-modal="true"
        aria-label={title}
        ref={ref}
        style={{ width }}
      >
        <header className="modal-head">
          <h2>{title}</h2>
          <Button variant="ghost" size="sm" icon="close" onClick={onClose} ariaLabel="Close" />
        </header>
        <div className="modal-body">{children}</div>
        {footer ? <footer className="modal-foot">{footer}</footer> : null}
      </div>
    </div>
  );
}

/* --------------------------------------------------------------- feedback */

export function Progress({ value, label }: { value: number; label?: string }) {
  const clamped = Math.max(0, Math.min(1, value));
  return (
    <div
      className="progress"
      role="progressbar"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={Math.round(clamped * 100)}
      aria-label={label ?? "progress"}
    >
      <div className="progress-bar" style={{ width: `${clamped * 100}%` }} />
    </div>
  );
}

export function Spinner({ size = 14 }: { size?: number }) {
  return <span className="spinner" style={{ width: size, height: size }} aria-hidden="true" />;
}

export function Note({
  children,
  tone = "info",
}: {
  children: ReactNode;
  tone?: "info" | "warn" | "error" | "ok";
}) {
  const icon: IconName = tone === "warn" || tone === "error" ? "alert" : tone === "ok" ? "check" : "info";
  return (
    <div className={`note note-${tone}`}>
      <Icon name={icon} size={15} />
      <div className="note-text">{children}</div>
    </div>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <div className="empty">{children}</div>;
}

export function Toolbar({ children }: { children: ReactNode }) {
  return <div className="toolbar">{children}</div>;
}
