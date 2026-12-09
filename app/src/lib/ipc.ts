/**
 * Typed wrappers for the Tauri IPC contract. Source of truth: docs/ipc.md.
 * All JSON fields are camelCase.
 */
import { Channel, invoke } from '@tauri-apps/api/core'

export type TaskKind = 'ping' | 'traceroute' | 'dns' | 'portscan' | 'whois' | 'telnet' | 'lanscan' | 'httpbench'
export const TASK_KINDS: TaskKind[] = ['ping', 'traceroute', 'dns', 'portscan', 'whois', 'telnet', 'lanscan', 'httpbench']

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

export interface TelnetParams {
  host: string
  port: number
  timeoutMs: number
  /** terminal size in character cells (fitted xterm) */
  cols: number
  rows: number
}

export interface LanscanParams {
  /** empty / omitted = auto */
  cidr?: string
  timeoutMs: number
  concurrency: number
  mdns: boolean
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

export interface ParamsMap {
  ping: PingParams
  traceroute: TracerouteParams
  dns: DnsParams
  portscan: PortscanParams
  whois: WhoisParams
  telnet: TelnetParams
  lanscan: LanscanParams
  httpbench: HttpbenchParams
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
  lanscan: LanscanItem
  httpbench: HttpbenchItem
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

export interface TelnetSummary {
  bytesIn: number
  bytesOut: number
  durationMs: number
}

export interface LanscanSummary {
  subnet: string
  scanned: number
  found: number
  elapsedMs: number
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

export interface SummaryMap {
  ping: PingSummary
  traceroute: TracerouteSummary
  dns: DnsSummary
  portscan: PortscanSummary
  whois: WhoisSummary
  telnet: TelnetSummary
  lanscan: LanscanSummary
  httpbench: HttpbenchSummary
}

// ---------- Events ----------

export type TaskEvent<K extends TaskKind = TaskKind> =
  | { type: 'started'; taskId: string }
  | { type: 'item'; data: ItemMap[K] }
  | { type: 'progress'; done: number; total: number; etaMs: number | null }
  | { type: 'log'; message: string }
  | { type: 'output'; data: number[] }
  | {
      type: 'finished'
      status: FinishStatus
      summary: SummaryMap[K] | null
      error: string | null
    }

export interface TaskHandlers<K extends TaskKind> {
  onStarted?: (taskId: string) => void
  onItem?: (item: ItemMap[K]) => void
  onProgress?: (p: { done: number; total: number; etaMs: number | null }) => void
  onLog?: (message: string) => void
  onOutput?: (bytes: Uint8Array) => void
  onFinished?: (f: { status: FinishStatus; summary: SummaryMap[K] | null; error: string | null }) => void
  /** Any event, after the specific handler ran. */
  onEvent?: (ev: TaskEvent<K>) => void
}

export interface RunningTask {
  taskId: string
  cancel: () => Promise<void>
  /** Telnet only: send bytes typed in the terminal */
  input: (data: Uint8Array | number[]) => Promise<void>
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
  capabilities: { icmp: boolean; arp: boolean; traceroute: boolean; httpbench: boolean }
}

export interface Server {
  id: string
  name: string
  host: string
  port?: number | null
  group: string
  tags: string[]
  notes: string
  sortOrder: number
}

export interface TaskResult<K extends TaskKind = TaskKind> {
  items: ItemMap[K][]
  summary: SummaryMap[K] | null
  error: string | null
  /** Telnet: raw session bytes (assumed number[] or text) */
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
