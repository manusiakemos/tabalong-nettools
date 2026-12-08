import type { Component } from 'vue'
import { Activity, FileSearch, Globe, History, Network, Radar, Route, Server, Settings, SquareTerminal } from 'lucide-vue-next'
import type { TaskKind } from './ipc'

export interface ToolMeta {
  kind: TaskKind
  /** route name, also i18n key under `tools.<kind>` */
  route: string
  path: string
  icon: Component
  /** whether the tool takes a port from `?port=` */
  usesPort?: boolean
}

export const TOOLS: ToolMeta[] = [
  { kind: 'ping', route: 'ping', path: '/ping', icon: Activity },
  { kind: 'traceroute', route: 'traceroute', path: '/traceroute', icon: Route },
  { kind: 'dns', route: 'dns', path: '/dns', icon: Globe },
  { kind: 'portscan', route: 'portscan', path: '/portscan', icon: Radar, usesPort: true },
  { kind: 'whois', route: 'whois', path: '/whois', icon: FileSearch },
  { kind: 'telnet', route: 'telnet', path: '/telnet', icon: SquareTerminal, usesPort: true },
  { kind: 'lanscan', route: 'lanscan', path: '/lanscan', icon: Network },
]

export const toolByKind = (kind: TaskKind) => TOOLS.find((t) => t.kind === kind)!

export const DATA_SCREENS = [
  { route: 'servers', path: '/servers', icon: Server, key: 'nav.servers' },
  { route: 'tasks', path: '/tasks', icon: History, key: 'nav.tasks' },
] as const

export const SETTINGS_SCREEN = { route: 'settings', path: '/settings', icon: Settings, key: 'nav.settings' } as const
