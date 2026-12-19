export type ModLoader = "vanilla" | "fabric" | "forge" | "quilt";

export interface ServerEntry {
  name: string;
  address: string;
}

export interface TextRun {
  text: string;
  color: string | null;
  bold: boolean;
  italic: boolean;
  underlined: boolean;
  strikethrough: boolean;
}

export interface PlayerSample {
  id: string;
  /** Plain account name - used for heads and kick/ban/op. */
  name: string;
  /** With the clan/rank tag, when the server shows one ("[MINT] Steve"). */
  displayName?: string;
}

export interface ServerStatus {
  motd: TextRun[];
  online: number | null;
  max: number | null;
  favicon: string | null;
  sample: PlayerSample[];
}

export interface OpEntry {
  uuid: string;
  name: string;
  level: number;
  bypassesPlayerLimit: boolean;
}

export interface WhitelistEntry {
  uuid: string;
  name: string;
}

export interface BannedPlayerEntry {
  uuid: string;
  name: string;
  created: string;
  source: string;
  expires: string;
  reason: string;
}

export type InstanceKind = "client" | "server";

export interface Instance {
  id: string;
  dirName: string;
  name: string;
  versionId: string;
  loader: ModLoader;
  loaderVersion: string | null;
  createdAt: string;
  lastPlayed: string | null;
  memoryMb: number;
  javaArgs: string | null;
  accountId: string | null;
  hasIcon: boolean;
  sortOrder: number;
  kind: InstanceKind;
  eulaAccepted: boolean;
  // Set for a server imported in place - its mods/world/config live here
  // directly instead of under Mint's own instances folder.
  externalDir: string | null;
  /** Server only: automatic restarts. */
  restartSchedule: RestartSchedule;
  /** Server only: start it again by itself if it crashes. */
  autoRestartOnCrash: boolean;
  /** Server only: sleep when empty (lazymc). */
  sleep: SleepSettings;
}

export interface SleepSettings {
  enabled: boolean;
  sleepAfterSecs: number;
  minimumOnlineSecs: number;
  /** 0 = use the server's current port. */
  publicPort: number;
  /** 0 = public port + 10000. */
  backendPort: number;
  motdSleeping: string;
  holdSecs: number;
  wakeWhitelist: boolean;
  realIps: boolean;
}

export interface RestartSchedule {
  enabled: boolean;
  mode: "daily" | "interval";
  /** "HH:MM", 24-hour, host's local time - for "daily". */
  times: string[];
  intervalHours: number;
}

export interface AdminLogEntry {
  time: string;
  actor: string;
  uuid: string;
  action: string;
  detail: string;
}

export interface ServerDetection {
  versionId: string;
  loader: ModLoader;
  loaderVersion: string | null;
}

export interface VersionManifestEntry {
  id: string;
  type: "release" | "snapshot" | "old_beta" | "old_alpha";
  url: string;
  releaseTime: string;
}

export interface GameProfile {
  username: string;
  uuid: string;
  accessToken: string;
  userType: "legacy" | "msa";
}

export interface AccountSummary {
  id: string;
  username: string;
}

export interface SkinInfo {
  id: string;
  state: "ACTIVE" | "INACTIVE";
  url: string;
  variant: "CLASSIC" | "SLIM";
}

export interface CapeInfo {
  id: string;
  state: "ACTIVE" | "INACTIVE";
  url: string;
  alias: string;
}

export interface ProfileDetails {
  id: string;
  name: string;
  skins: SkinInfo[];
  capes: CapeInfo[];
}

export interface ThemeOpacity {
  sidebar: number;
  modsPanel: number;
}

export interface Settings {
  offlineUsername: string | null;
  microsoftClientId: string | null;
  backgroundTheme: string | null;
  themeOpacity: Record<string, ThemeOpacity>;
  /** "primary" | "secondary" | "muted" -> "#rrggbb"; missing = default. */
  textColors: Record<string, string>;
  /** 0-1: the dark boxes behind text over the background image. */
  textBackdropOpacity: number;
  customBackgroundNames: Record<string, string>;
  experimentalServerInstances: boolean;
  experimentalConfigsLogsTabs: boolean;
  remoteAdminEnabled: boolean;
  remoteAdminPort: number;
  remoteAdminInstanceId: string | null;
  remoteAdminFullAccessUuids: string[];
  remoteAdminFullAccessByInstance: Record<string, string[]>;
  remoteAdminTunnelInstanceIds: string[];
  remoteAdminTunnelLegacyInstanceId: string | null;
  remoteAdminTunnelEnabled: boolean;
  spaciousInstanceView: boolean;
}

export interface CustomBackgroundInfo {
  id: string;
  name: string;
}

export interface PortableUpdateInfo {
  version: string;
  notes: string;
  downloadUrl: string;
}

export interface LaunchProgressEvent {
  instanceId: string;
  stage: "java" | "client" | "server" | "libraries" | "assets" | "launching" | "running" | "exited" | "error";
  message: string;
  current: number;
  total: number;
}

export interface InstanceLogEvent {
  instanceId: string;
  line: string;
}

export interface RunningInstance {
  pid: number;
  /** Absent for a running server instance - there's no account involved. */
  accountUuid: string | null;
  accountUsername: string | null;
}

export interface TpsInfo {
  tps: number;
  mspt: number;
}

export interface ServerPlayerCount {
  online: number;
  max: number;
}

export interface ServerInstanceStats {
  online: number | null;
  max: number | null;
  tps: number | null;
  memoryMb: number | null;
  cpuPercent: number | null;
}

export interface ProcessStats {
  cpuPercent: number;
  memoryMb: number;
  systemUsedMemoryMb: number;
  systemTotalMemoryMb: number;
  /** Unix seconds the process started. */
  startTime: number;
}

export interface ShaderPackList {
  /** `enabled` marks the one active pack - Iris runs one at a time. */
  packs: ResourcePackFile[];
  /** Iris runs on Fabric and Quilt only. */
  loaderSupported: boolean;
  irisInstalled: boolean;
}

/** What a running client is doing, read off its log (see client_activity.rs). */
export interface ClientActivity {
  state: "menu" | "joining" | "server" | "failed" | "disconnected" | "singleplayer";
  player: string | null;
  server: string | null;
  serverName: string | null;
  world: string | null;
  /** "HH:MM" (24h) from the log. */
  since: string | null;
  reason: string | null;
}

export interface RestartCountdownEvent {
  instanceId: string;
  /** Seconds left in the pre-restart warning, or `null` once the countdown
   * has ended - either because it ran its course (a stop+relaunch is now
   * underway) or was canceled (the server was left running). */
  secondsRemaining: number | null;
}

export interface InstanceRunningEvent {
  instanceId: string;
  running: boolean;
  pid?: number;
  accountUuid?: string;
  accountUsername?: string;
}

export interface ModFile {
  fileName: string;
  size: number;
  enabled: boolean;
  isDependency: boolean;
}

/** A server another admin's machine is sharing over the remote admin API -
 * see remote_api.rs/remote_client.rs. Not a local `Instance` at all (no
 * folder, no local process) - `token` authorizes every call to `host:port`. */
export interface RemoteServerLink {
  id: string;
  name: string;
  host: string;
  port: number;
  token: string;
  versionId: string;
  loader: ModLoader;
  hasIcon: boolean;
  /** Set for a server linked through Mint Connect (a connection code)
   * instead of an address - `host`/`port` are then a loopback proxy. */
  nodeId: string | null;
}

export interface ResourcePackFile {
  fileName: string;
  size: number;
  enabled: boolean;
}

export interface ConfigEntry {
  fileName: string;
  size: number;
  isDir: boolean;
}

export interface LogEntry {
  fileName: string;
  size: number;
  modifiedAt: string | null;
}

export interface ResourcePackDetails {
  fileName: string;
  size: number;
  found: boolean;
  projectId: string | null;
  title: string | null;
  description: string | null;
  iconUrl: string | null;
  author: string | null;
  downloads: number | null;
  currentVersion: string | null;
  categories: string[];
  projectUrl: string | null;
}

export interface ModSearchResult {
  projectId: string;
  slug: string;
  title: string;
  description: string;
  author: string;
  downloads: number;
  iconUrl: string | null;
  installed: boolean;
  upToDate: boolean | null;
}

export interface ModSearchPage {
  hits: ModSearchResult[];
  totalHits: number;
}

export interface ModProjectDetails {
  projectId: string;
  title: string;
  description: string;
  iconUrl: string | null;
  author: string | null;
  downloads: number;
  clientSide: string;
  serverSide: string;
  categories: string[];
  latestVersion: string | null;
  projectUrl: string;
}

export interface InstalledModInfo {
  projectId: string;
  title: string;
  fileName: string;
}

/** One version of a Modrinth project (see `modrinth::ModVersionInfo`). */
export interface ModVersionInfo {
  id: string;
  versionNumber: string;
  name: string;
  versionType: string;
  datePublished: string;
  gameVersions: string[];
  loaders: string[];
  compatible: boolean;
  installed: boolean;
}

export interface InstallSummary {
  installed: InstalledModInfo[];
  alreadyInstalled: string[];
}

export interface ModUpdateInfo {
  fileName: string;
  projectId: string | null;
  title: string | null;
  iconUrl: string | null;
  currentVersion: string | null;
  latestVersion: string | null;
  updateAvailable: boolean;
  downloadUrl: string | null;
  /** `false` only when there's no known build of this mod at all for the
   * game version/loader the check ran against - distinct from
   * `updateAvailable: false`, which is also true of a mod that's already on
   * the latest version for that target (`compatible: true` there). */
  compatible: boolean;
}

export interface ModDetails {
  fileName: string;
  size: number;
  enabled: boolean;
  isDependency: boolean;
  found: boolean;
  projectId: string | null;
  title: string | null;
  description: string | null;
  iconUrl: string | null;
  author: string | null;
  downloads: number | null;
  currentVersion: string | null;
  clientSide: string | null;
  serverSide: string | null;
  categories: string[];
  projectUrl: string | null;
}

export interface FabricLoaderInfo {
  version: string;
  stable: boolean;
}

export type LauncherKind = "official" | "multiMc" | "curseForge" | "modrinth";

export interface SuggestedPath {
  label: string;
  path: string;
}

export interface ImportProgressEvent {
  name: string;
  current: number;
  total: number;
  message: string;
}

export interface ImportCandidate {
  launcher: LauncherKind;
  name: string;
  sourcePath: string;
  minecraftDir: string;
  versionId: string;
  loader: ModLoader;
  loaderVersion: string | null;
  iconBase64: string | null;
  sizeBytes: number;
}

export interface LoginUrlInfo {
  url: string;
}

export interface ServerInfo {
  localIp: string | null;
  port: number;
  levelName: string;
  motd: TextRun[];
  /** Unix seconds the server process started, while running. */
  startedAt: number | null;
  addedToMint: string;
  lastStarted: string | null;
  worldCreated: string | null;
  worldRunSeconds: number | null;
  totalPlayersJoined: number;
  totalPlaytimeSeconds: number;
  topPlayers: { name: string; playtimeSeconds: number }[];
  worldSizeBytes: number;
  modCount: number;
  opCount: number;
  whitelistCount: number;
  banCount: number;
  /** Remote view only: the host's public IP (`null` if its lookup failed or
   * `ipsHidden`), and whether this admin lacks the full access needed to
   * see the host's addresses at all. */
  publicIp?: string | null;
  ipsHidden?: boolean;
  /** Remote view only: the owner's domain/DDNS name, if they set one. */
  domain?: string | null;
}

export interface ScreenshotFile {
  fileName: string;
  size: number;
  modifiedAt: string | null;
}
