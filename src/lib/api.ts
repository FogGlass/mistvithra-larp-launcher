import { invoke } from "@tauri-apps/api/core";
import type {
  Bootstrap,
  CacheStats,
  ComponentStatus,
  Config,
  GameStatus,
  HardwareInfo,
  IniDoc,
  IniUpdate,
  InstallCandidate,
  LaunchReport,
  MigrateOutcome,
  SpaceInfo,
  UpdatePrefs,
  UpdateSource,
  ZipResult,
} from "../types";

/** Typed wrappers around the Rust command surface. */
export const api = {
  bootstrap: () => invoke<Bootstrap>("bootstrap"),
  saveConfig: (config: Config) => invoke<Bootstrap>("save_config", { config }),
  scanInstalls: (root?: string) => invoke<InstallCandidate[]>("scan_installs", { root: root ?? null }),
  chooseInstall: (path: string) => invoke<Bootstrap>("choose_install", { path }),
  setGameDir: (path: string) => invoke<Bootstrap>("set_game_dir", { path }),
  setScanRoot: (path: string) => invoke<Bootstrap>("set_scan_root", { path }),
  refreshHardware: () => invoke<Bootstrap>("refresh_hardware"),
  gpuList: () => invoke<HardwareInfo>("gpu_list"),
  nvSet: (mb: number) => invoke<Bootstrap>("nv_set", { mb }),
  nvRemove: () => invoke<Bootstrap>("nv_remove"),
  cacheStats: () => invoke<CacheStats>("cache_stats"),
  cacheClear: (full: boolean) => invoke<Bootstrap>("cache_clear", { full }),
  nvidiaCacheInfo: () => invoke<CacheStats>("nvidia_cache_info"),
  nvidiaCacheClear: () => invoke<CacheStats>("nvidia_cache_clear"),
  componentsStatus: () => invoke<ComponentStatus[]>("components_status"),
  componentInstall: (kind: string) => invoke<Bootstrap>("component_install", { kind }),
  componentFromDir: (kind: string, source: string) =>
    invoke<Bootstrap>("component_from_dir", { kind, source }),
  componentSetDir: (kind: string, path: string) =>
    invoke<Bootstrap>("component_set_dir", { kind, path }),
  openPath: (path: string) => invoke<void>("open_path", { path }),
  openUrl: (url: string) => invoke<void>("open_url", { url }),
  spaceInfo: (path: string) => invoke<SpaceInfo>("space_info", { path }),
  moveDataDir: (path: string, migrate: boolean) =>
    invoke<MigrateOutcome>("move_data_dir", { path, migrate }),
  moveCacheDir: (path: string, migrate: boolean) =>
    invoke<MigrateOutcome>("move_cache_dir", { path, migrate }),
  resetDir: (kind: string) => invoke<Bootstrap>("reset_dir", { kind }),
  deleteOldDir: (path: string) => invoke<Bootstrap>("delete_old_dir", { path }),
  launchGame: () => invoke<LaunchReport>("launch_game"),
  stopGame: () => invoke<Bootstrap>("stop_game"),
  gameStatus: () => invoke<GameStatus>("game_status"),
  zipLogs: () => invoke<ZipResult>("zip_logs"),
  logTail: (kind: "play" | "launcher" | "crash") => invoke<string>("log_tail", { kind }),
  probeLarpConfig: () => invoke<string>("probe_larp_config"),
  readIni: (kind: "options" | "settings" | "controls") => invoke<IniDoc>("read_ini", { kind }),
  writeIni: (kind: "options" | "settings" | "controls", updates: IniUpdate[]) =>
    invoke<IniDoc>("write_ini", { kind, updates }),
  installLocalPackage: (archive: string, target: string) =>
    invoke<Bootstrap>("install_local_package", { archive, target }),
  updateCheck: () => invoke<void>("update_check"),
  updateDownload: () => invoke<void>("update_download"),
  updateApply: (manual: boolean) => invoke<Bootstrap>("update_apply", { manual }),
  updateRollback: () => invoke<Bootstrap>("update_rollback"),
  updateSkip: (version: string) => invoke<Bootstrap>("update_skip", { version }),
  updateCancel: () => invoke<void>("update_cancel"),
  updatePrefs: (prefs: UpdatePrefs) => invoke<Bootstrap>("update_prefs", { prefs }),
  calibrateVersion: (version: string) => invoke<Bootstrap>("calibrate_version", { version }),
  setAppearance: (appearance: string) => invoke<void>("set_appearance", { appearance }),
  setLanguage: (language: string) => invoke<void>("set_language", { language }),
  setRoute: (route: string) => invoke<Bootstrap>("set_route", { route }),
  setSources: (sources: UpdateSource[]) => invoke<Bootstrap>("set_sources", { sources }),
  setPrerelease: (enabled: boolean) => invoke<Bootstrap>("set_prerelease", { enabled }),
  setUpdateRules: (lineKeywords: Record<string, string[]>, assetPatterns: Record<string, string>) =>
    invoke<Bootstrap>("set_update_rules", { lineKeywords, assetPatterns }),
  selectAsset: (name: string) => invoke<Bootstrap>("select_asset", { name }),
  consentUnverifiedDownload: (accepted: boolean) =>
    invoke<Bootstrap>("consent_unverified_download", { accepted }),
  openDownloadDir: () => invoke<void>("open_download_dir"),
};

/** Turns an unknown rejection into a readable sentence. */
export function errorText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  return String(error ?? "");
}
