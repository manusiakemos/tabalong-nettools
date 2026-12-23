/** Pure helpers for the Wi-Fi Analyzer: channel maths, overlap geometry and channel advice. */
import type { WifiBand, WifiChannelRating, WifiConnection, WifiItem, WifiNetwork } from './ipc'

export const WIFI_BANDS: WifiBand[] = ['2.4', '5', '6']

export const bandLabel = (band: WifiBand) => `${band} GHz`

/** Centre frequency in MHz of a 20 MHz channel. */
export function channelFreq(band: WifiBand, channel: number): number {
  if (band === '2.4') return channel === 14 ? 2484 : 2407 + channel * 5
  if (band === '5') return 5000 + channel * 5
  return channel === 2 ? 5935 : 5950 + channel * 5
}

const range = (from: number, to: number, step: number) =>
  Array.from({ length: Math.floor((to - from) / step) + 1 }, (_, i) => from + i * step)

/** Channel numbers along the frequency axis of each band. */
export const AXIS_CHANNELS: Record<WifiBand, number[]> = {
  '2.4': range(1, 14, 1),
  '5': [...range(36, 64, 4), ...range(100, 144, 4), ...range(149, 177, 4)],
  '6': range(1, 233, 4),
}

export const BAND_SPAN: Record<WifiBand, [number, number]> = {
  '2.4': [2400, 2495],
  '5': [5160, 5895],
  '6': [5945, 7125],
}

/** 5 GHz channels 52 to 144 share spectrum with radar (DFS). */
export const DFS_RANGE: [number, number] = [5250, 5730]

/** True when two different networks use some of the same spectrum. */
export function intersects(a: WifiNetwork, b: WifiNetwork): boolean {
  return a.id !== b.id && a.band === b.band && a.lowMhz < b.highMhz && b.lowMhz < a.highMhz
}

/** Networks seen this round that share spectrum with `n`, strongest first. */
export function overlappingWith(n: WifiNetwork, networks: WifiNetwork[]): WifiNetwork[] {
  return networks.filter((x) => x.missed === 0 && intersects(n, x)).sort((a, b) => b.rssiDbm - a.rssiDbm)
}

/** The same SSID keeps the same colour across rounds, the graph and the lists (see style.css). */
export function seriesColor(n: Pick<WifiNetwork, 'id' | 'ssid'>): string {
  const key = n.ssid || n.id
  let h = 2166136261
  for (let i = 0; i < key.length; i++) h = Math.imul(h ^ key.charCodeAt(i), 16777619)
  return `var(--wifi-c${((h >>> 0) % 10) + 1})`
}

/** Signal bars; the limits are those of `Quality::of_signal` in netkit. */
export function signalLevel(dbm: number): 1 | 2 | 3 | 4 {
  return dbm >= -55 ? 4 : dbm >= -67 ? 3 : dbm >= -75 ? 2 : 1
}

type Translate = (key: string, named?: Record<string, unknown>) => string

/** The connected network as the scan listed it. */
export function connectedNetwork(item: WifiItem | null | undefined): WifiNetwork | null {
  const id = item?.analysis?.connectedId
  return item?.networks?.find((n) => (id ? n.id === id : n.connected)) ?? null
}

/** The link in use. Rounds saved before 0.7.0 only have the scanned network, so no quality. */
export function connectionOf(item: WifiItem): WifiConnection | null {
  if (item.connection !== undefined) return item.connection
  const n = connectedNetwork(item)
  if (!n) return null
  const { id, ssid, bssid, band, channel, widthMhz, rssiDbm } = n
  return { id, ssid, bssid, band, channel, widthMhz, rssiDbm, signal: null, quality: null, interferers: null }
}

/** Channel, width and band, as far as they are known. */
export function connectionPlace(c: Pick<WifiConnection, 'band' | 'channel' | 'widthMhz'>, t: Translate): string[] {
  const parts: string[] = []
  if (c.channel !== null) parts.push(t('wifi.channelN', { n: c.channel }))
  if (c.widthMhz !== null) parts.push(`${c.widthMhz} MHz`)
  if (c.band !== null) parts.push(bandLabel(c.band))
  return parts
}

/** How good the link is and why, shared by the screen and the exported report. */
export function connectionVerdict(
  c: WifiConnection,
  hasOverlaps: boolean,
  t: Translate,
): { title: string; detail: string } | null {
  if (!c.quality || !c.signal) return null
  const around = c.interferers === null ? 'unknown' : c.interferers > 0 ? 'crowded' : hasOverlaps ? 'weaker' : 'none'
  return {
    title: t(`wifi.quality.${c.quality}`),
    detail: `${t(`wifi.signalIs.${c.signal}`)} ${t(`wifi.around.${around}`, { n: c.interferers ?? 0 })}`,
  }
}

/** "36-48" for an 80 MHz candidate block, "6" for a 20 MHz one. */
export function blockLabel(r: WifiChannelRating): string {
  if (r.band === '2.4' || r.widthMhz <= 20) return String(r.channel)
  return `${r.channel}-${r.channel + (r.widthMhz / 20 - 1) * 4}`
}

export interface ChannelAdvice {
  /** the connected AP should move to this candidate */
  move: WifiChannelRating[]
  /** the connected AP already has the best candidate of its band */
  keep: WifiChannelRating[]
  /** quietest candidate of bands where the connected AP is not */
  quiet: WifiChannelRating[]
  /** quieter DFS candidates, offered as an alternative */
  dfs: WifiChannelRating[]
}

export function channelAdvice(channels: WifiChannelRating[], connected: WifiNetwork | null): ChannelAdvice {
  const out: ChannelAdvice = { move: [], keep: [], quiet: [], dfs: [] }
  for (const band of WIFI_BANDS) {
    const list = channels.filter((c) => c.band === band)
    const best = list.find((c) => c.best)
    const alt = list.find((c) => c.bestDfs && !c.current)
    if (alt) out.dfs.push(alt)
    if (!best) continue
    const current = list.find((c) => c.current)
    if (current) {
      const alreadyBest =
        current.best || current.loadDbm === null || (best.loadDbm !== null && current.loadDbm <= best.loadDbm)
      if (alreadyBest) out.keep.push(current)
      else out.move.push(best)
    } else if (connected?.band === band) {
      // The AP sits between the usual channels (e.g. channel 3 on 2.4 GHz).
      out.move.push(best)
    } else {
      out.quiet.push(best)
    }
  }
  return out
}

/** The advice as sentences, shared by the screen and the exported report. */
export function adviceLines(a: ChannelAdvice, t: Translate): string[] {
  const join = (list: WifiChannelRating[]) =>
    list.map((r) => t('wifi.adviceItem', { channel: r.channel, band: bandLabel(r.band) })).join(t('wifi.and'))
  const lines: string[] = []
  if (a.move.length) lines.push(t('wifi.adviceMove', { list: join(a.move) }))
  else if (a.keep.length) lines.push(t('wifi.adviceKeep'))
  if (a.quiet.length) {
    const connected = a.move.length > 0 || a.keep.length > 0
    lines.push(t(connected ? 'wifi.adviceOther' : 'wifi.adviceQuiet', { list: join(a.quiet) }))
  }
  if (a.dfs.length) lines.push(t('wifi.adviceDfs', { list: join(a.dfs) }))
  return lines
}

/** Error codes the backend puts in front of `finished.error`, mapped to i18n keys. */
const ERROR_CODES = {
  'location-permission': { key: 'locationPermission', page: 'app' },
  'location-off': { key: 'locationOff', page: 'location' },
  'wifi-off': { key: 'wifiOff', page: null },
  'no-adapter': { key: 'noAdapter', page: null },
} as const

export function wifiError(error: string | null) {
  const code = error?.match(/(?:^|: )(location-permission|location-off|wifi-off|no-adapter):/)?.[1]
  return code ? ERROR_CODES[code as keyof typeof ERROR_CODES] : null
}
