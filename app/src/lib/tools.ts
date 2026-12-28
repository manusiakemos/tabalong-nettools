import type { Component } from 'vue'
import { Activity, Calculator, CircleGauge, FileSearch, Gauge, Globe, History, KeyRound, MapPin, Network, Radar, Route, Server, Settings, Sparkles, SquareTerminal, Wifi } from 'lucide-vue-next'
import type { TaskKind } from './ipc'
import { currentPlatform, isDesktop, type Platform } from './platform'

/** `subnet` computes its result on screen, so it is a tool but never a task. */
export type ToolKind = TaskKind | 'subnet'

export interface ToolMeta {
  kind: ToolKind
  /** route name, also i18n key under `tools.<kind>` */
  route: string
  path: string
  icon: Component
  /** whether the tool takes a port from `?port=` */
  usesPort?: boolean
  /** hidden on iOS and Android */
  desktopOnly?: boolean
  /** listed only on these platforms; omitted = all. Outside Tauri every tool is listed. */
  platforms?: Platform[]
}

const ALL_TOOLS: ToolMeta[] = [
  { kind: 'ping', route: 'ping', path: '/ping', icon: Activity },
  { kind: 'traceroute', route: 'traceroute', path: '/traceroute', icon: Route },
  { kind: 'dns', route: 'dns', path: '/dns', icon: Globe },
  { kind: 'portscan', route: 'portscan', path: '/portscan', icon: Radar, usesPort: true },
  { kind: 'whois', route: 'whois', path: '/whois', icon: FileSearch },
  { kind: 'ipinfo', route: 'ipinfo', path: '/ipinfo', icon: MapPin },
  { kind: 'telnet', route: 'telnet', path: '/telnet', icon: SquareTerminal, usesPort: true },
  { kind: 'ssh', route: 'ssh', path: '/ssh', icon: KeyRound, usesPort: true },
  { kind: 'lanscan', route: 'lanscan', path: '/lanscan', icon: Network },
  { kind: 'subnet', route: 'subnet', path: '/subnet', icon: Calculator },
  // iOS has no public scan API and Linux has no backend.
  { kind: 'wifi', route: 'wifi', path: '/wifi', icon: Wifi, platforms: ['macos', 'windows', 'android'] },
  { kind: 'httpbench', route: 'httpbench', path: '/httpbench', icon: Gauge, usesPort: true, desktopOnly: true },
  { kind: 'speedtest', route: 'speedtest', path: '/speedtest', icon: CircleGauge },
]

const os = currentPlatform()

/** Tools available on this platform; every menu reads this list. */
export const TOOLS: ToolMeta[] = ALL_TOOLS.filter(
  (t) => (!t.desktopOnly || isDesktop()) && (!t.platforms || os === null || t.platforms.includes(os)),
)

export const toolAvailable = (kind: ToolKind) => TOOLS.some((t) => t.kind === kind)

/** Any known kind, also one hidden here (e.g. history imported from desktop). */
export const toolByKind = (kind: TaskKind) => ALL_TOOLS.find((t) => t.kind === kind)!

export const DATA_SCREENS = [
  { route: 'servers', path: '/servers', icon: Server, key: 'nav.servers' },
  { route: 'tasks', path: '/tasks', icon: History, key: 'nav.tasks' },
] as const

/** Listed only while the AI assistant is turned on. */
export const AI_SCREEN = { route: 'ai', path: '/ai', icon: Sparkles, key: 'nav.ai' } as const

export const SETTINGS_SCREEN = { route: 'settings', path: '/settings', icon: Settings, key: 'nav.settings' } as const
