import { createContext, useContext } from "react";
import { enUS } from "./en-US";
import { zhCN, type Dict } from "./zh-CN";

export type Lang = "zh-CN" | "en-US";

export const LANGUAGES: { id: Lang; label: string }[] = [
  { id: "zh-CN", label: "简体中文" },
  { id: "en-US", label: "English" },
];

const DICTS: Record<Lang, Dict> = { "zh-CN": zhCN, "en-US": enUS };

function lookup(dict: Dict, key: string): string | undefined {
  let node: unknown = dict;
  for (const part of key.split(".")) {
    if (typeof node !== "object" || node === null) return undefined;
    node = (node as Record<string, unknown>)[part];
  }
  return typeof node === "string" ? node : undefined;
}

function interpolate(text: string, vars?: Record<string, string | number>): string {
  if (!vars) return text;
  return text.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in vars ? String(vars[name]) : match,
  );
}

/** Resolves a dotted key, falling back to Simplified Chinese and then the key. */
export function translate(lang: Lang, key: string, vars?: Record<string, string | number>): string {
  const value = lookup(DICTS[lang], key) ?? lookup(zhCN, key);
  return interpolate(value ?? key, vars);
}

export type TFunction = (key: string, vars?: Record<string, string | number>) => string;

export const I18nContext = createContext<{ lang: Lang; t: TFunction }>({
  lang: "zh-CN",
  t: (key, vars) => translate("zh-CN", key, vars),
});

export function useT(): { lang: Lang; t: TFunction } {
  return useContext(I18nContext);
}

export type { Dict };
