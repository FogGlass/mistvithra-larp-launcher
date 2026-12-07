// Mirrors of the Rust payloads (serde `rename_all = "camelCase"`).

export type Appearance = "auto" | "dark" | "light";
export type Channel = "nvidia" | "amd";

export interface UpdatePrefs {
  intervalMinutes: number;
  customIntervalMinutes: number;
  checkOnStartup: boolean;
  autoDownload: boolean;
  autoApply: boolean;
  applyDelayMinutes: number;
  applyOnLaunchOnly: boolean;
  backupKeep: number;
  skipped: string[];
  etag: string;
  lastCheck: number;
  backoffUntil: number;
  backoffReason: string;
  rateRemaining: number;
  mirror: string;
  applyAfter: number;
}

export interface RunRecord {
  exitCode: number;
  hex: string;
  startedAt: number;
  endedAt: number;
  console: string;
  version: string;
  crashOffset: string;
  logPath: string;
  closedEarly: boolean;
}

export interface Config {
  schemaVersion: number;
  appearance: Appearance;
  language: string;
  gameDir: string;
  gameId: string;
  installDir: string;
  scanRoot: string;
  dataDir: string;
  cacheDir: string;
  componentDirs: Record<string, string>;
  channel: Channel;
  channelPinned: boolean;
  installedVersion: string;
  /** SHA-256 of bin\larp.exe -> the release version it was known to be. */
  exeRecords: Record<string, string>;
  consolePreset: string;
  streamBudget: string;
  pipelineWaitMs: number;
  skipIntro: boolean;
  closeAfterLaunch: boolean;
  nvHeapMb: number;
  extraEnv: Record<string, string>;
  update: UpdatePrefs;
  lastRun: RunRecord | null;
}

export interface GpuInfo {
  name: string;
  vendor: string;
  vramMb: number;
  driver: string;
  software: boolean;
}

export interface HardwareInfo {
  gpus: GpuInfo[];
  primary: GpuInfo | null;
  multiGpu: boolean;
  ramMb: number;
  cpu: string;
  os: string;
  build: string;
  elevated: boolean;
}

export interface InstallCandidate {
  path: string;
  name: string;
  valid: boolean;
  missing: string[];
  hasData: boolean;
  hasCache: boolean;
  hasOptions: boolean;
  version: string;
}

export interface InstallInfo {
  path: string;
  valid: boolean;
  missing: string[];
  buildLabel: string;
  dataDir: string;
  cacheDir: string;
  defaultDataDir: string;
  defaultCacheDir: string;
  dataCustom: boolean;
  cacheCustom: boolean;
  shadersFiles: number;
  shadersReady: boolean;
  logsDir: string;
  savesDir: string;
  savesFiles: number;
  savesBytes: number;
  dataFiles: number;
  gameExe: string;
  gameExePresent: boolean;
  optionsPath: string;
  settingsPath: string;
  controlsPath: string;
}

export interface Recommendations {
  console: string;
  budget: string;
  heapMb: number;
  vramMb: number;
}

export interface CacheStats {
  path: string;
  exists: boolean;
  totalBytes: number;
  totalFiles: number;
  clearableBytes: number;
  pipelineBytes: number;
  pipelineFiles: number;
}

export interface NvStatus {
  available: boolean;
  currentMb: number | null;
  raw: string;
  elevated: boolean;
}

export interface ComponentFile {
  name: string;
  present: boolean;
  size: number;
  signed: boolean;
  signer: string;
  version: string;
}

export interface ComponentStatus {
  kind: string;
  title: string;
  vendor: string;
  dir: string;
  defaultDir: string;
  custom: boolean;
  ready: boolean;
  verified: boolean;
  version: string;
  files: ComponentFile[];
  page: string;
  pinned: string;
  license: string;
}

export interface ReleaseAsset {
  name: string;
  url: string;
  size: number;
  kind: string;
}

export interface ReleaseInfo {
  tag: string;
  version: string;
  title: string;
  notes: string;
  notesTruncated: boolean;
  publishedAt: string;
  prerelease: boolean;
  draft: boolean;
  channel: string;
  assets: ReleaseAsset[];
  htmlUrl: string;
  cacheLabel: string;
  shaMap: Record<string, string>;
}

export interface BackupInfo {
  version: string;
  path: string;
  size: number;
  created: number;
}

/** Numeric comparison of the installed version against the newest release. */
export type Relation = "newer" | "equal" | "older" | "unknown";

/** What the updater is doing. Never expresses the version comparison. */
export type UpdateActivity =
  | "idle"
  | "checking"
  | "downloading"
  | "ready"
  | "applying"
  | "updated"
  | "failed"
  | "deferred"
  | "blocked";

export interface ReleaseSummary {
  version: string;
  tag: string;
  title: string;
  prerelease: boolean;
  publishedAt: string;
}

export interface UpdateState {
  activity: UpdateActivity;
  message: string;
  error: string;

  /** Installed release version, empty when it could not be established. */
  installedVersion: string;
  /** version-info | manifest | record | cli | config | unknown */
  installedSource: string;
  installedHash: string;
  /** bin\larp.exe was replaced outside the launcher. */
  modifiedExternally: boolean;
  /** The version label may no longer describe the current executable. */
  versionUncertain: boolean;
  relation: Relation;
  latestVersion: string;
  /** The user asked not to be prompted again; does not change the text. */
  skipped: boolean;
  recent: ReleaseSummary[];

  release: ReleaseInfo | null;
  progress: number;
  downloaded: number;
  total: number;
  lastCheck: number;
  nextCheck: number;
  backoffUntil: number;
  backoffReason: string;
  rateRemaining: number;
  mirror: string;
  pending: boolean;
  pendingVersion: string;
  applyAfter: number;
  downloadedPath: string;
  expectedSha: string;
  assetName: string;
  backups: BackupInfo[];
  updatedTo: string;
  needsCacheClear: boolean;
  needsShaderRebuild: boolean;
  channel: string;
  prereleaseChannel: boolean;
  installPresent: boolean;
}

export interface EnvSpec {
  name: string;
  group: string;
  kind: "bool" | "enum" | "number" | "string";
  default: string;
  values: string[];
  min: number | null;
  max: number | null;
  helpZh: string;
  helpEn: string;
}

export interface IniEntry {
  section: string;
  key: string;
  value: string;
}

export interface IniDoc {
  path: string;
  exists: boolean;
  text: string;
  entries: IniEntry[];
}

export interface Bootstrap {
  config: Config;
  appVersion: string;
  configPath: string;
  appDir: string;
  scanRoot: string;
  installs: InstallCandidate[];
  install: InstallInfo | null;
  hardware: HardwareInfo;
  recommendations: Recommendations;
  components: ComponentStatus[];
  cache: CacheStats;
  nv: NvStatus;
  lastRun: RunRecord | null;
  gameRunning: boolean;
  update: UpdateState;
  envSpecs: EnvSpec[];
  localPackage: string;
  logsZip: string;
  platform: string;
  elevated: boolean;
}

export interface LaunchReport {
  pid: number;
  console: string;
  budget: string;
  appliedUpdate: boolean;
  warning: string;
}

export interface GameStatus {
  running: boolean;
  pid: number | null;
  startedAt: number;
  lastRun: RunRecord | null;
  /** Title of the game window, e.g. `LarpCity v1.2.3`, when visible. */
  windowTitle: string;
}

export interface SpaceInfo {
  path: string;
  freeBytes: number;
  totalBytes: number;
  filesystem: string;
  kind: string;
  ntfsOk: boolean;
  message: string;
}

export interface MigrateOutcome {
  ok: boolean;
  message: string;
  copiedFiles: number;
  copiedBytes: number;
  sourceFiles: number;
  sourceBytes: number;
  verified: boolean;
  oldDir: string;
  canDeleteOld: boolean;
}

export interface ZipResult {
  zipPath: string;
  output: string;
}

export interface IniUpdate {
  section: string;
  key: string;
  value: string;
}

export interface ComponentProgress {
  kind: string;
  message: string;
  progress: number;
}
