/**
 * Speed Test helpers shared by the screen, the profile dialog and the results.
 */
import type { SpeedtestItem, SpeedtestParams, SpeedtestServer } from './ipc'

export type ThroughputPhase = 'download' | 'upload'
export type ThroughputItem = Extract<SpeedtestItem, { phase: ThroughputPhase }>
export type PingProbe = Extract<SpeedtestItem, { phase: 'ping' }>

export const IPERF3_PORT = 5201

/** An http(s) URL with a host. */
export function isHttpUrl(raw: string): boolean {
  if (!/^https?:\/\/[^/\s?#]+/i.test(raw)) return false
  try {
    new URL(raw)
    return true
  } catch {
    return false
  }
}

function urlHost(raw: string): string {
  try {
    return new URL(raw).hostname.replace(/^\[|\]$/g, '')
  } catch {
    return ''
  }
}

/** Whether a valid URL carries `user[:password]@`. */
export function hasCredentials(raw: string): boolean {
  const u = new URL(raw)
  return !!(u.username || u.password)
}

/** Host a profile talks to (no scheme, port or credentials). */
export function serverHost(s: SpeedtestServer): string {
  return s.protocol === 'iperf3' ? s.host : urlHost(s.downloadUrl)
}

export function serverName(s: SpeedtestServer): string {
  return s.label || serverHost(s)
}

/** `host:port` as shown next to the picker (no credentials). */
export function serverAddress(s: SpeedtestServer): string {
  if (s.protocol === 'iperf3') return `${s.host.includes(':') ? `[${s.host}]` : s.host}:${s.port}`
  try {
    return new URL(s.downloadUrl).host
  } catch {
    return s.downloadUrl
  }
}

/** The three URLs of a LibreSpeed server; empty while the base URL is not usable yet. */
export function librespeedUrls(base: string): Pick<SpeedtestServer, 'downloadUrl' | 'uploadUrl' | 'pingUrl'> {
  const root = base
    .trim()
    .replace(/[?#].*$/, '')
    .replace(/\/+$/, '')
  if (!isHttpUrl(root)) return { downloadUrl: '', uploadUrl: '', pingUrl: '' }
  return {
    downloadUrl: `${root}/backend/garbage.php?ckSize=100`,
    uploadUrl: `${root}/backend/empty.php`,
    pingUrl: `${root}/backend/empty.php`,
  }
}

/** Base URL of a profile filled in as LibreSpeed, or null for hand-written URLs. */
export function librespeedBase(s: SpeedtestServer): string | null {
  const m = /^(.*)\/backend\/garbage\.php\?ckSize=100$/.exec(s.downloadUrl)
  if (!m) return null
  const urls = librespeedUrls(m[1])
  return urls.uploadUrl === s.uploadUrl && urls.pingUrl === s.pingUrl ? m[1] : null
}

/** Stored history may drop `user:password@`; compare URLs without it. */
const withoutUserinfo = (url: string) => url.replace(/^(https?:\/\/)[^/?#]*@/i, '$1')

/** The saved profile a past run was made with, if it still exists unchanged. */
export function findProfile(list: SpeedtestServer[], p: SpeedtestParams): SpeedtestServer | undefined {
  return list.find((s) => {
    if (s.protocol !== p.protocol || serverName(s) !== p.server) return false
    if (s.protocol === 'iperf3') return s.host === p.host && s.port === p.port
    return (
      s.insecure === p.insecure &&
      withoutUserinfo(s.downloadUrl) === withoutUserinfo(p.downloadUrl) &&
      withoutUserinfo(s.uploadUrl) === withoutUserinfo(p.uploadUrl) &&
      withoutUserinfo(s.pingUrl) === withoutUserinfo(p.pingUrl)
    )
  })
}

/** Mean of the counted (non warm-up) samples; the last sample while still warming up. */
export function meanMbps(samples: ThroughputItem[]): number | null {
  if (!samples.length) return null
  const counted = samples.filter((s) => !s.warmup)
  if (!counted.length) return samples[samples.length - 1].mbps
  return counted.reduce((a, s) => a + s.mbps, 0) / counted.length
}
