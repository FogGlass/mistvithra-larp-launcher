import { createContext, useContext } from "react";
import type { Bootstrap, Config, UpdatePrefs } from "../types";

export type Tone = "info" | "ok" | "warn" | "error";

export interface AppApi {
  data: Bootstrap;
  /** Identifier of the action currently running, or null. */
  busy: string | null;
  /** Runs an action with busy state and error handling. */
  run: (key: string, fn: () => Promise<unknown>, success?: string) => Promise<unknown>;
  /** Switches the visible page. */
  navigate: (page: "overview" | "directories" | "diagnostics") => void;
  /** Replaces the whole bootstrap payload. */
  setData: (data: Bootstrap) => void;
  /** Merges a config patch and persists it. */
  updateConfig: (patch: Partial<Config>) => Promise<void>;
  /** Merges an update-preference patch and persists it. */
  updatePrefs: (patch: Partial<UpdatePrefs>) => Promise<void>;
  refresh: () => Promise<void>;
  toast: (text: string, tone?: Tone) => void;
  openAdvanced: () => void;
  /** Opens the "stop the game" confirmation. */
  requestStopGame: () => void;
}

export const AppContext = createContext<AppApi | null>(null);

export function useApp(): AppApi {
  const value = useContext(AppContext);
  if (!value) throw new Error("AppContext is missing");
  return value;
}
