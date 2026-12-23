/**
 * Typed wrappers for the Tauri IPC contract. Source of truth: docs/ipc.md.
 * All JSON fields are camelCase.
 */
import { Channel, invoke } from '@tauri-apps/api/core'

export type TaskKind =
  | 'ping'
  | 'traceroute'
  | 'dns'
  | 'portscan'
  | 'whois'
  | 'telnet'
  | 'ssh'
  | 'lanscan'
  | 'wifi'
  | 'httpbench'
  | 'speedtest'
  | 'ipinfo'
export const TASK_KINDS: TaskKind[] = [
  'ping',
  'traceroute',
  'dns',
  'portscan',
  'whois',
  'ipinfo',
  'telnet',
  'ssh',
  'lanscan',
  'wifi',
  'httpbench',
  'speedtest',
]

export type FinishStatus = 'ok' | 'cancelled' | 'error'
export type TaskStatus = 'running' | FinishStatus

// ---------- Params ----------

export interface PingParams {
  host: string
  /** 0 = continuous */
  count: number
  intervalMs: number
  size: number
  timeoutMs: number
  mode: 'auto' | 'icmp' | 'tcp'
  tcpPort: number
}

export interface TracerouteParams {
  host: string
  maxHops: number
  timeoutMs: number
  probes: number
}

export const DNS_RECORD_TYPES = ['A', 'AAAA', 'CNAME', 'MX', 'NS', 'TXT', 'SOA', 'PTR'] as const
export type DnsRecordType = (typeof DNS_RECORD_TYPES)[number]

export interface DnsParams {
  name: string
  recordTypes: string[]
  /** system | cloudflare | google | <ip> */
  resolver: string
}

export const PORT_PRESETS = ['web', 'mail', 'database', 'remote', 'common'] as const
export type PortPreset = (typeof PORT_PRESETS)[number]

export interface PortscanParams {
  host: string
  /** "22,80,8000-8100" or a preset name */
  ports: string
  timeoutMs: number
  concurrency: number
  grabBanner: boolean
}

export interface WhoisParams {
  query: string
}

export interface IpinfoParams {
  /** address or host name; empty = the public addresses of this device */
  query: string
}

export interface TelnetParams {
  host: string
  port: number
  timeoutMs: number
  /** terminal size in character cells (fitted xterm) */
  cols: number
  rows: number
}

export type SshAuthMethod = 'password' | 'key' | 'saved'

/**
 * SSH auth. Secrets (password, privateKey, passphrase) are only sent to the
 * backend; stored tasks keep `{ method, credentialId? }`.
 */
export function redactSshAuth(auth: SshAuth): SshAuth {
  return auth.credentialId ? { method: auth.method, credentialId: auth.credentialId } : { method: auth.method }
}

export interface SshAuth {
  method: SshAuthMethod
  password?: string
  /** OpenSSH / PEM text */
  privateKey?: string
  passphrase?: string
  credentialId?: string
}

export interface SshParams {
  host: string
  port: number
  username: string
  auth: SshAuth
  timeoutMs: number
  cols: number
  rows: number
  /** 0 = off */
  keepaliveSec: number
}

export interface LanscanParams {
  /** empty / omitted = auto */
  cidr?: string
  timeoutMs: number
  concurrency: number
  mdns: boolean
}

export interface WifiParams {
  /** 1 = scan once, 0 = keep scanning until Stop */
  count: number
  /** raised by the backend to the platform minimum (5 s desktop, 30 s Android) */
  intervalSec: number
}

/** HTTP Benchmark limits, enforced again in Rust (netkit::httpbench). */
export const HTTPBENCH_MAX_CONNECTIONS = 64
export const HTTPBENCH_MAX_DURATION_SEC = 30
export const HTTPBENCH_METHODS = ['GET', 'HEAD', 'POST', 'PUT', 'PATCH', 'DELETE', 'OPTIONS'] as const

export interface HttpbenchParams {
  url: string
  method: string
  /** one `Name: value` per line */
  headers: string
  body: string
  connections: number
  durationSec: number
  timeoutMs: number
  /** skip TLS certificate checks */
  insecure: boolean
}

/** Speed Test limits, enforced again in Rust (netkit). */
export const SPEEDTEST_MAX_STREAMS = 16
export const SPEEDTEST_MAX_DURATION_SEC = 30
/** Highest data cap per direction, in MB. */
export const SPEEDTEST_MAX_CAP_MB = 100_000

export type SpeedtestProtocol = 'http' | 'iperf3'

/** Speed test server profile, stored in settings (`speedtestServers`). */
export interface SpeedtestServer {
  id: string
  label: string
  protocol: SpeedtestProtocol
  downloadUrl: string
  uploadUrl: string
  pingUrl: string
  insecure: boolean
  host: string
  port: number
}

export interface SpeedtestParams {
  protocol: SpeedtestProtocol
  /** profile label, shown in results */
  server: string
  // protocol http
  /** GET, large file / LibreSpeed garbage.php */
  downloadUrl: string
  /** POST target whose body the server discards; '' = upload skipped */
  uploadUrl: string
  /** small GET; '' = ICMP (TCP connect fallback) to the download host */
  pingUrl: string
  /** skip TLS certificate checks */
  insecure: boolean
  // protocol iperf3
  host: string
  port: number
  // which parts run (at least one must be true)
  ping: boolean
  download: boolean
  upload: boolean
  /** 1-16 */
  streams: number
  /** 1-30, per direction */
  durationSec: number
  /** data cap per direction in MB (10^6 bytes); 0 = none */
  maxMb: number
}

export interface ParamsMap {
  ping: PingParams
  traceroute: TracerouteParams
  dns: DnsParams
  portscan: PortscanParams
  whois: WhoisParams
  telnet: TelnetParams
  ssh: SshParams
  lanscan: LanscanParams
  wifi: WifiParams
  httpbench: HttpbenchParams
  speedtest: SpeedtestParams
  ipinfo: IpinfoParams
}

// ---------- Items ----------

export interface PingItem {
  seq: number
  ip: string
  method: 'icmp' | 'tcp'
  ok: boolean
  rttMs?: number | null
  ttl?: number | null
  bytes?: number | null
  /** reason for a failed packet, e.g. timeout or unreachable */
  note?: string | null
}

export interface TracerouteItem {
  ttl: number
  ip?: string | null
  hostname?: string | null
  rttsMs: (number | null)[]
  reached: boolean
}

export interface DnsItem {
  recordType: string
  name: string
  ttl: number
  value: string
}

export type PortState = 'open' | 'closed' | 'filtered'
export interface PortscanItem {
  port: number
  state: PortState
  service?: string | null
  banner?: string | null
  rttMs?: number | null
}

export interface WhoisItem {
  server: string
  text: string
}

export interface IpinfoItem {
  ip: string
  version: 4 | 6
  /** false when the service has no data for this address */
  found: boolean
  /** ISO 3166-1 alpha-2 */
  country?: string | null
  /** ISO 3166-2 code without the country part */
  region?: string | null
  city?: string | null
  /** position and time zone are only set when the region or city is known */
  latitude?: number | null
  longitude?: number | null
  accuracyKm?: number | null
  timeZone?: string | null
  asn?: number | null
  org?: string | null
  hostname?: string | null
}

export interface LanscanItem {
  ip: string
  hostname?: string | null
  mac?: string | null
  rttMs?: number | null
  sources: string[]
  services: string[]
  /** true for the device running the app */
  isSelf: boolean
}

export type WifiBand = '2.4' | '5' | '6'

export interface WifiNetwork {
  /** stable across rounds (BSSID when known) */
  id: string
  /** null = hidden network, or the OS hid the name */
  ssid: string | null
  /** lowercase aa:bb:cc:dd:ee:ff */
  bssid: string | null
  rssiDbm: number
  band: WifiBand
  /** primary channel number */
  channel: number
  widthMhz: number
  /** centre of the whole channel */
  centerMhz: number
  lowMhz: number
  highMhz: number
  security: string | null
  /** Wi-Fi generation 4..7 */
  generation: number | null
  connected: boolean
  /** 0 = seen this round; 1..3 = not seen for N rounds */
  missed: number
  /** other APs on the same primary channel with signal >= -80 dBm */
  cochannel: number
  /** other APs partially overlapping (different primary) with signal >= -80 dBm */
  overlapping: number
}

export interface WifiOverlap {
  /** WifiNetwork.id */
  id: string
  /** same primary channel (shared airtime) or partial overlap (noise, collisions) */
  kind: 'cochannel' | 'overlap'
  overlapMhz: number
  severity: 'high' | 'medium' | 'low'
  /** same SSID as the connected network (mesh or extender) */
  sameSsid: boolean
}

export interface WifiChannelRating {
  band: WifiBand
  /** primary/first channel of the candidate block */
  channel: number
  widthMhz: number
  lowMhz: number
  highMhz: number
  /** APs overlapping this candidate (the connected AP excluded) */
  aps: number
  /** combined power of the overlapping APs; null = nothing overlaps. Lower is better */
  loadDbm: number | null
  dfs: boolean
  current: boolean
  best: boolean
  /** a DFS candidate that is lower than the best non-DFS one */
  bestDfs: boolean
}

export interface WifiAnalysis {
  connectedId: string | null
  /** networks overlapping the connected one, worst first */
  overlaps: WifiOverlap[]
  /** candidate channels per band, in channel order */
  channels: WifiChannelRating[]
}

export type WifiQuality = 'excellent' | 'good' | 'fair' | 'poor'

/** The link this device uses now. */
export interface WifiConnection {
  /** WifiNetwork.id; null = the scan did not list this network */
  id: string | null
  ssid: string | null
  bssid: string | null
  band: WifiBand | null
  channel: number | null
  widthMhz: number | null
  /** null = the OS did not report a signal */
  rssiDbm: number | null
  /** quality by signal alone */
  signal: WifiQuality | null
  /** `signal`, one step lower when there are interferers */
  quality: WifiQuality | null
  /** overlapping networks less than 10 dB below this signal, or above it; null = unknown */
  interferers: number | null
}

/** One scan round. Recent Tasks stores only the last one. */
export interface WifiItem {
  /** 1-based */
  round: number
  /** ms since epoch */
  at: number
  /** Android throttled this scan; the data is from an earlier one */
  stale: boolean
  /** the OS hid SSIDs and BSSIDs */
  namesHidden: boolean
  /** null = not on Wi-Fi; missing before 0.6.1 */
  connection?: WifiConnection | null
  networks: WifiNetwork[]
  analysis: WifiAnalysis
}

/** One-second window of an HTTP Benchmark run (the last one may be shorter). */
export interface HttpbenchItem {
  /** seconds since start, at the end of the window */
  t: number
  rps: number
  requests: number
  errors: number
  p50Ms?: number | null
  p99Ms?: number | null
}

/** Speed Test: one item per ping probe; download/upload send one every 250 ms. */
export type SpeedtestItem =
  | { phase: 'ping'; seq: number; rttMs: number | null }
  | {
      phase: 'download' | 'upload'
      /** seconds since the phase started */
      t: number
      /** over the last 250 ms */
      mbps: number
      /** cumulative in this phase */
      bytes: number
      /** true while the sample is not counted (TCP ramp-up) */
      warmup: boolean
    }

/**
 * Port Scan: when more than 1024 ports are scanned, only open ports are streamed
 * as items; the summary still counts closed/filtered.
 * LAN Scan: items are upserts keyed by `ip` (see useTask).
 */
export interface ItemMap {
  ping: PingItem
  traceroute: TracerouteItem
  dns: DnsItem
  portscan: PortscanItem
  whois: WhoisItem
  telnet: never
  ssh: never
  lanscan: LanscanItem
  wifi: WifiItem
  httpbench: HttpbenchItem
  speedtest: SpeedtestItem
  ipinfo: IpinfoItem
}

// ---------- Summaries ----------

export interface PingSummary {
  ip: string
  method: 'icmp' | 'tcp'
  sent: number
  received: number
  lossPct: number
  minMs?: number | null
  avgMs?: number | null
  maxMs?: number | null
  jitterMs?: number | null
}

export interface TracerouteSummary {
  ip: string
  hops: number
  reached: boolean
}

export interface DnsSummary {
  resolver: string
  count: number
  elapsedMs: number
}

export interface PortscanSummary {
  ip: string
  scanned: number
  open: number
  closed: number
  filtered: number
  /** every open port, also when the stream only carried open ports (> 1024 ports scanned) */
  openPorts: number[]
  elapsedMs: number
}

export interface WhoisSummary {
  registrar?: string | null
  created?: string | null
  updated?: string | null
  expires?: string | null
  nameServers: string[]
  servers: string[]
}

export interface IpinfoSummary {
  /** true for the addresses of this device */
  own: boolean
  /** the host name that was resolved, if the query was one */
  host?: string | null
  /** LAN addresses of this device (own lookup only) */
  local: { name: string; ip: string }[]
}

export interface TelnetSummary {
  bytesIn: number
  bytesOut: number
  durationMs: number
}

export interface SshSummary {
  ip: string
  port: number
  username: string
  authMethod: SshAuthMethod
  hostKeyFingerprint: string
  serverVersion?: string | null
  bytesIn: number
  bytesOut: number
  durationMs: number
}

export interface LanscanSummary {
  subnet: string
  scanned: number
  found: number
  elapsedMs: number
  /** TCP ports a device on the path answers for every address (missing before 0.1.4) */
  interceptedPorts?: number[]
}

export interface WifiSummary {
  rounds: number
  networks: number
  connected: { ssid: string | null; band: WifiBand; channel: number; widthMhz: number } | null
  /** overlaps with severity high or medium */
  overlaps: number
}

export interface HttpbenchSummary {
  url: string
  ip: string
  connections: number
  durationMs: number
  requests: number
  rps: number
  /** response body bytes */
  bodyBytes: number
  bytesPerSec: number
  latency: {
    avgMs: number
    stdevMs: number
    maxMs: number
    p50Ms: number
    p75Ms: number
    p90Ms: number
    p99Ms: number
  } | null
  statusCodes: { code: number; count: number }[]
  /** responses outside 2xx/3xx */
  non2xx: number
  errors: { connect: number; timeout: number; read: number; total: number }
}

export interface SpeedtestPing {
  method: 'http' | 'icmp' | 'tcp'
  sent: number
  received: number
  minMs: number | null
  avgMs: number | null
  maxMs: number | null
  jitterMs: number | null
}

export interface SpeedtestPhase {
  /** null = nothing measured */
  mbps: number | null
  /** bytes moved in this direction, warm-up included */
  bytes: number
  durationMs: number
  streams: number
  /** iperf3 only, when the sender reports it */
  retransmits: number | null
  /** phase failed or partly failed */
  error: string | null
}

export interface SpeedtestSummary {
  protocol: SpeedtestProtocol
  server: string
  /** host the test talked to (no credentials) */
  host: string
  ip: string
  ping: SpeedtestPing | null
  /** null = not run */
  download: SpeedtestPhase | null
  upload: SpeedtestPhase | null
  bytesTotal: number
}

export interface SummaryMap {
  ping: PingSummary
  traceroute: TracerouteSummary
  dns: DnsSummary
  portscan: PortscanSummary
  whois: WhoisSummary
  telnet: TelnetSummary
  ssh: SshSummary
  lanscan: LanscanSummary
  wifi: WifiSummary
  httpbench: HttpbenchSummary
  speedtest: SpeedtestSummary
  ipinfo: IpinfoSummary
}

// ---------- Events ----------

export type TaskEvent<K extends TaskKind = TaskKind> =
  | { type: 'started'; taskId: string }
  | { type: 'item'; data: ItemMap[K] }
  | { type: 'progress'; done: number; total: number; etaMs: number | null }
  | { type: 'log'; message: string }
  | { type: 'output'; data: number[] }
  | ({ type: 'hostKey' } & HostKeyPrompt)
  | { type: 'connected'; serverVersion: string | null }
  | {
      type: 'finished'
      status: FinishStatus
      summary: SummaryMap[K] | null
      error: string | null
    }

/** SSH: host key not known yet, or different from the stored one. */
export interface HostKeyPrompt {
  host: string
  port: number
  algorithm: string
  /** `SHA256:...` */
  fingerprint: string
  status: 'new' | 'changed'
  /** only for `changed` */
  knownFingerprint: string | null
}

export interface TaskHandlers<K extends TaskKind> {
  onStarted?: (taskId: string) => void
  onItem?: (item: ItemMap[K]) => void
  onProgress?: (p: { done: number; total: number; etaMs: number | null }) => void
  onLog?: (message: string) => void
  onOutput?: (bytes: Uint8Array) => void
  onHostKey?: (prompt: HostKeyPrompt) => void
  onConnected?: (serverVersion: string | null) => void
  onFinished?: (f: { status: FinishStatus; summary: SummaryMap[K] | null; error: string | null }) => void
  /** Any event, after the specific handler ran. */
  onEvent?: (ev: TaskEvent<K>) => void
}

export interface RunningTask {
  taskId: string
  cancel: () => Promise<void>
  /** Telnet / SSH: send bytes typed in the terminal */
  input: (data: Uint8Array | number[]) => Promise<void>
  /** Telnet (NAWS) / SSH (window-change): terminal size in cells */
  resize: (cols: number, rows: number) => Promise<void>
}

// ---------- Commands: tasks ----------

export function taskStart<K extends TaskKind>(
  kind: K,
  target: string,
  params: ParamsMap[K],
  onEvent: Channel<TaskEvent<K>>,
): Promise<string> {
  return invoke<string>('task_start', { kind, target, params, onEvent })
}

export function taskCancel(taskId: string): Promise<void> {
  return invoke<void>('task_cancel', { taskId })
}

export function taskInput(taskId: string, data: Uint8Array | number[]): Promise<void> {
  return invoke<void>('task_input', { taskId, data: Array.from(data) })
}

export function taskResize(taskId: string, cols: number, rows: number): Promise<void> {
  return invoke<void>('task_resize', { taskId, cols, rows })
}

/**
 * Starts a task and streams its events to handlers.
 * Resolves once the backend has accepted the task and returned its id.
 */
export async function runTask<K extends TaskKind>(
  kind: K,
  target: string,
  params: ParamsMap[K],
  handlers: TaskHandlers<K>,
): Promise<RunningTask> {
  const channel = new Channel<TaskEvent<K>>()
  channel.onmessage = (ev) => {
    switch (ev.type) {
      case 'started':
        handlers.onStarted?.(ev.taskId)
        break
      case 'item':
        handlers.onItem?.(ev.data)
        break
      case 'progress':
        handlers.onProgress?.({ done: ev.done, total: ev.total, etaMs: ev.etaMs ?? null })
        break
      case 'log':
        handlers.onLog?.(ev.message)
        break
      case 'output':
        handlers.onOutput?.(Uint8Array.from(ev.data))
        break
      case 'hostKey':
        handlers.onHostKey?.({
          host: ev.host,
          port: ev.port,
          algorithm: ev.algorithm,
          fingerprint: ev.fingerprint,
          status: ev.status,
          knownFingerprint: ev.knownFingerprint ?? null,
        })
        break
      case 'connected':
        handlers.onConnected?.(ev.serverVersion ?? null)
        break
      case 'finished':
        handlers.onFinished?.({
          status: ev.status,
          summary: (ev.summary ?? null) as SummaryMap[K] | null,
          error: ev.error ?? null,
        })
        break
    }
    handlers.onEvent?.(ev)
  }
  const taskId = await taskStart(kind, target, params, channel)
  return {
    taskId,
    cancel: () => taskCancel(taskId),
    input: (data) => taskInput(taskId, data),
    resize: (cols, rows) => taskResize(taskId, cols, rows),
  }
}

// ---------- Commands: local data ----------

export interface NetInterface {
  name: string
  ip: string
  prefix: number
  cidr: string
}

export interface NetInfo {
  interfaces: NetInterface[]
  platform: string
  capabilities: { icmp: boolean; arp: boolean; traceroute: boolean; httpbench: boolean; wifi: boolean }
}

/** Opens the OS page where the permission or switch the Wi-Fi scan needs can be changed. */
export const wifiOpenSettings = (page: 'location' | 'app') => invoke<void>('wifi_open_settings', { page })

export interface Server {
  id: string
  name: string
  host: string
  port?: number | null
  group: string
  tags: string[]
  notes: string
  sortOrder: number
  /** default SSH user for this server */
  sshUser?: string | null
  /** saved SSH credential to use */
  sshCredentialId?: string | null
}

export interface TaskResult<K extends TaskKind = TaskKind> {
  items: ItemMap[K][]
  summary: SummaryMap[K] | null
  error: string | null
  /** Telnet only: raw session bytes (number[] or text). SSH output is never stored. */
  output?: number[] | string | null
  /** `log` messages emitted while the task ran */
  logs?: string[] | null
  /** true when the stored result was cut short to fit storage limits */
  truncated?: boolean | null
}

export interface TaskRow<K extends TaskKind = TaskKind> {
  id: string
  kind: K
  target: string
  params: ParamsMap[K]
  status: TaskStatus
  startedAt: number
  durationMs?: number | null
  result?: TaskResult<K> | null
}

export const netInfo = () => invoke<NetInfo>('net_info')

export const serversList = () => invoke<Server[]>('servers_list')
export const serverSave = (server: Server) => invoke<Server>('server_save', { server })
export const serverDelete = (id: string) => invoke<void>('server_delete', { id })
export const serversReorder = (ids: string[]) => invoke<void>('servers_reorder', { ids })
export const serversImport = (servers: Server[]) => invoke<number>('servers_import', { servers })

export const tasksList = (limit: number, kind?: TaskKind) =>
  invoke<TaskRow[]>('tasks_list', kind ? { limit, kind } : { limit })
export const taskGet = (id: string) => invoke<TaskRow>('task_get', { id })
export const taskDelete = (id: string) => invoke<void>('task_delete', { id })
export const tasksClear = () => invoke<void>('tasks_clear')

export const settingsGet = () => invoke<Record<string, string>>('settings_get')
export const settingSet = (key: string, value: string) => invoke<void>('setting_set', { key, value })

/** True when running inside the Tauri webview (false in a plain browser via `vite`). */
export const isTauri = () =>
  typeof window !== 'undefined' && '__TAURI_INTERNALS__' in (window as unknown as Record<string, unknown>)

// ---------- SSH: host keys ----------

export interface KnownHost {
  id: string
  host: string
  port: number
  algorithm: string
  fingerprint: string
  addedAt: number
}

/** `fingerprint` must be the one from the `hostKey` event being answered; the backend rejects any other. */
export const sshHostkeyReply = (taskId: string, fingerprint: string, accept: boolean, remember: boolean) =>
  invoke<void>('ssh_hostkey_reply', { taskId, fingerprint, accept, remember })
export const knownHostsList = () => invoke<KnownHost[]>('known_hosts_list')
export const knownHostDelete = (id: string) => invoke<void>('known_host_delete', { id })

// ---------- SSH: saved credentials (secrets live in the OS keychain) ----------

export type SshCredentialKind = 'password' | 'key'

export interface SshCredential {
  id: string
  label: string
  username: string
  kind: SshCredentialKind
  keyType?: string | null
  keyFingerprint?: string | null
  createdAt: number
}

export type SshSecret = { password: string } | { privateKey: string; passphrase?: string }

export const keychainAvailable = () => invoke<boolean>('keychain_available')
export const sshCredentialsList = () => invoke<SshCredential[]>('ssh_credentials_list')
/** id '' = new; secret null = keep the stored secret */
export const sshCredentialSave = (credential: SshCredential, secret: SshSecret | null) =>
  invoke<SshCredential>('ssh_credential_save', { credential, secret })
export const sshCredentialDelete = (id: string) => invoke<void>('ssh_credential_delete', { id })

// ---------- SFTP (on top of a running `ssh` task) ----------

export type SftpEntryKind = 'file' | 'dir' | 'symlink' | 'other'

export interface SftpEntry {
  name: string
  path: string
  kind: SftpEntryKind
  size: number
  modified: number | null
  /** e.g. "rwxr-xr-x" */
  permissions: string
}

export type TransferEvent =
  | { type: 'progress'; transferId: string; done: number; total: number }
  | { type: 'finished'; transferId: string; status: FinishStatus; error?: string | null }

export const sftpHome = (taskId: string) => invoke<string>('sftp_home', { taskId })
export const sftpList = (taskId: string, path: string) => invoke<SftpEntry[]>('sftp_list', { taskId, path })
export const sftpMkdir = (taskId: string, path: string) => invoke<void>('sftp_mkdir', { taskId, path })
export const sftpRename = (taskId: string, from: string, to: string) => invoke<void>('sftp_rename', { taskId, from, to })
export const sftpRemove = (taskId: string, path: string, isDir: boolean) =>
  invoke<void>('sftp_remove', { taskId, path, isDir })
export const sftpDownload = (taskId: string, remotePath: string, localPath: string, onProgress: Channel<TransferEvent>) =>
  invoke<string>('sftp_download', { taskId, remotePath, localPath, onProgress })
export const sftpUpload = (taskId: string, localPath: string, remotePath: string, onProgress: Channel<TransferEvent>) =>
  invoke<string>('sftp_upload', { taskId, localPath, remotePath, onProgress })
export const sftpCancel = (transferId: string) => invoke<void>('sftp_cancel', { transferId })

// ---------- AI (BYOK, docs/ipc.md "AI") ----------

export type AiKind = 'openai' | 'anthropic' | 'gemini'

/** Provider profile, stored in settings (`aiProviders`). The key lives in the keychain. */
export interface AiProvider {
  id: string
  label: string
  kind: AiKind
  baseUrl: string
  model: string
  /** plain http to a host that is not a known local address, allowed by the user */
  allowHttp?: boolean
}

/** A tool call from the model; `signature` must be sent back unchanged (Gemini). */
export interface AiToolCall {
  id: string
  name: string
  arguments: Record<string, unknown>
  signature?: string
}

/** A tool the model may call; `parameters` is a JSON Schema object. */
export interface AiToolSpec {
  name: string
  description: string
  parameters: Record<string, unknown>
}

export interface AiChatMessage {
  role: 'user' | 'assistant' | 'tool'
  content: string
  /** assistant: the tools it called */
  toolCalls?: AiToolCall[]
  /** tool: the call this result answers */
  toolCallId?: string
  /** tool: the tool name */
  name?: string
}

export type AiEvent =
  | { type: 'delta'; text: string }
  | { type: 'toolCall'; call: AiToolCall }
  | { type: 'done'; stopReason: string | null }
  | { type: 'error'; message: string }

const providerArg = (p: AiProvider) => ({
  id: p.id,
  kind: p.kind,
  baseUrl: p.baseUrl,
  model: p.model,
  allowHttp: p.allowHttp === true,
})

/** The key is bound to the origin of `baseUrl`; it is never sent anywhere else. */
export function aiKeySet(providerId: string, key: string, baseUrl: string, allowHttp = false): Promise<void> {
  return invoke<void>('ai_key_set', { providerId, key, baseUrl, allowHttp })
}

export function aiKeyDelete(providerId: string): Promise<void> {
  return invoke<void>('ai_key_delete', { providerId })
}

export function aiKeyHas(providerId: string, baseUrl: string): Promise<boolean> {
  return invoke<boolean>('ai_key_has', { providerId, baseUrl })
}

export function aiModels(provider: AiProvider): Promise<string[]> {
  return invoke<string[]>('ai_models', { provider: providerArg(provider) })
}

export function aiChat(
  provider: AiProvider,
  system: string,
  messages: AiChatMessage[],
  onEvent: Channel<AiEvent>,
  tools?: AiToolSpec[],
): Promise<string> {
  return invoke<string>('ai_chat', { provider: providerArg(provider), system, messages, tools: tools ?? null, onEvent })
}

export function aiCancel(requestId: string): Promise<void> {
  return invoke<void>('ai_cancel', { requestId })
}

// ---------- SSH exec (AI assistant commands) ----------

export interface ExecOutput {
  stdout: string
  stderr: string
  /** null when killed by a signal, timed out, or cancelled */
  exitCode: number | null
  signal: string | null
  timedOut: boolean
  cancelled: boolean
  truncated: boolean
  durationMs: number
}

/** Runs one command on its own channel of a connected `ssh` task (no PTY). */
export function sshExec(taskId: string, execId: string, command: string, timeoutMs?: number): Promise<ExecOutput> {
  return invoke<ExecOutput>('ssh_exec', { taskId, execId, command, timeoutMs: timeoutMs ?? null })
}

export function sshExecCancel(execId: string): Promise<void> {
  return invoke<void>('ssh_exec_cancel', { execId })
}

/** The SSH login of a saved server as the user approved it. */
export interface ExpectedLogin {
  host: string
  port: number | null
  sshUser: string | null
  credentialId: string
}

/**
 * Logs in to a saved server with its saved SSH credential, runs one command
 * (no PTY) and disconnects (AI DevOps). Refused when the server's login no
 * longer matches `expected`. A host key question arrives on `onHostKey`;
 * answer it with `sshHostkeyReply(execId, ...)`. Stop with `sshExecCancel(execId)`.
 */
export function serverExec(
  serverId: string,
  execId: string,
  command: string,
  expected: ExpectedLogin,
  timeoutMs: number,
  onHostKey: (prompt: HostKeyPrompt) => void,
): Promise<ExecOutput> {
  const onEvent = new Channel<TaskEvent>()
  onEvent.onmessage = (ev) => {
    if (ev.type === 'hostKey') {
      onHostKey({
        host: ev.host,
        port: ev.port,
        algorithm: ev.algorithm,
        fingerprint: ev.fingerprint,
        status: ev.status,
        knownFingerprint: ev.knownFingerprint ?? null,
      })
    }
  }
  return invoke<ExecOutput>('server_exec', { serverId, execId, command, expected, timeoutMs, onEvent })
}
