/**
 * Optional country lookup for public IP addresses via https://api.country.is.
 *
 * Privacy rules:
 * - only literal, publicly routable IPs are ever sent (never hostnames,
 *   private, loopback, link-local, CGNAT, multicast, or reserved ranges);
 * - nothing is sent when the `ipFlags` setting is off or outside the Tauri app.
 */
import { platform } from '@tauri-apps/plugin-os'
import { isTauri } from './ipc'
import { isIpv4, isIpv6 } from './net'
import { useSettingsStore } from '@/stores/settings'

const ENDPOINT = 'https://api.country.is/'
const TIMEOUT_MS = 4000
const MAX_CONCURRENT = 4
/** Network errors and timeouts are retried after this long; "unknown" answers are kept for the session. */
const RETRY_AFTER_MS = 60_000

// ---------- address classification ----------

function v4Octets(ip: string): number[] | null {
  return isIpv4(ip) ? ip.split('.').map(Number) : null
}

function isPublicIpv4(ip: string): boolean {
  const o = v4Octets(ip)
  if (!o) return false
  const [a, b, c] = o
  if (a === 0) return false // 0.0.0.0/8 "this network"
  if (a === 10) return false // 10/8 private
  if (a === 127) return false // loopback
  if (a === 100 && b >= 64 && b <= 127) return false // 100.64/10 CGNAT
  if (a === 169 && b === 254) return false // link-local
  if (a === 172 && b >= 16 && b <= 31) return false // 172.16/12 private
  if (a === 192 && b === 168) return false // 192.168/16 private
  if (a === 192 && b === 0 && (c === 0 || c === 2)) return false // IETF assignments, TEST-NET-1
  if (a === 198 && (b === 18 || b === 19)) return false // benchmarking
  if (a === 198 && b === 51 && c === 100) return false // TEST-NET-2
  if (a === 203 && b === 0 && c === 113) return false // TEST-NET-3
  if (a >= 224) return false // multicast and reserved, incl. broadcast
  return true
}

/** Expand an IPv6 literal into 8 hextets, or null if invalid. */
function v6Hextets(ip: string): number[] | null {
  if (!isIpv6(ip)) return null
  let s = ip
  // Embedded IPv4 tail (e.g. ::ffff:1.2.3.4)
  const tail = s.match(/(\d+\.\d+\.\d+\.\d+)$/)
  if (tail) {
    const o = v4Octets(tail[1])
    if (!o) return null
    s = s.slice(0, -tail[1].length) + `${((o[0] << 8) | o[1]).toString(16)}:${((o[2] << 8) | o[3]).toString(16)}`
  }
  const [head, rest] = s.split('::')
  const h = head ? head.split(':') : []
  const r = rest !== undefined && rest !== '' ? rest.split(':') : []
  const fill = rest !== undefined ? 8 - h.length - r.length : 0
  const parts = [...h, ...Array(Math.max(0, fill)).fill('0'), ...r]
  if (parts.length !== 8) return null
  return parts.map((p) => parseInt(p, 16))
}

function isPublicIpv6(ip: string): boolean {
  const x = v6Hextets(ip)
  if (!x) return false
  if (x.every((v) => v === 0)) return false // :: unspecified
  if (x.slice(0, 7).every((v) => v === 0) && x[7] === 1) return false // ::1 loopback
  // IPv4-mapped ::ffff:a.b.c.d -> judge by the IPv4 address
  if (x.slice(0, 5).every((v) => v === 0) && x[5] === 0xffff) {
    return isPublicIpv4(`${x[6] >> 8}.${x[6] & 255}.${x[7] >> 8}.${x[7] & 255}`)
  }
  const first = x[0]
  if ((first & 0xffc0) === 0xfe80) return false // fe80::/10 link-local
  if ((first & 0xfe00) === 0xfc00) return false // fc00::/7 unique local
  if ((first & 0xff00) === 0xff00) return false // ff00::/8 multicast
  if (first === 0x2001 && x[1] === 0x0db8) return false // 2001:db8::/32 documentation
  if (first === 0) return false // other ::/8 reserved forms (IPv4-compatible etc.)
  return true
}

/** True only for literal, publicly routable IPv4/IPv6 addresses. Hostnames return false. */
export function isPublicIp(raw: string | null | undefined): boolean {
  if (!raw) return false
  const ip = raw.trim()
  if (ip.includes('%')) return false // zone id implies link-local scope
  return isPublicIpv4(ip) || isPublicIpv6(ip)
}

// ---------- lookup ----------

interface CacheEntry {
  country: string | null
  /** epoch ms after which a negative entry may be retried; Infinity = keep */
  until: number
}

const cache = new Map<string, CacheEntry>()
const inflight = new Map<string, Promise<string | null>>()
let active = 0
const waiting: (() => void)[] = []

async function acquire() {
  if (active < MAX_CONCURRENT) {
    active++
    return
  }
  await new Promise<void>((resolve) => waiting.push(resolve))
  active++
}

function release() {
  active--
  waiting.shift()?.()
}

export function ipFlagsEnabled(): boolean {
  return isTauri() && useSettingsStore().values.ipFlags
}

async function fetchCountry(ip: string): Promise<string | null> {
  await acquire()
  const ctrl = new AbortController()
  const timer = setTimeout(() => ctrl.abort(), TIMEOUT_MS)
  try {
    const res = await fetch(ENDPOINT + encodeURIComponent(ip), {
      signal: ctrl.signal,
      headers: { Accept: 'application/json' },
      credentials: 'omit',
      referrerPolicy: 'no-referrer',
    })
    if (!res.ok) {
      // Unknown or rejected address: remember for the session.
      cache.set(ip, { country: null, until: Infinity })
      return null
    }
    const body = (await res.json()) as { country?: unknown }
    const cc = typeof body.country === 'string' ? body.country.toUpperCase() : ''
    const country = /^[A-Z]{2}$/.test(cc) ? cc : null
    cache.set(ip, { country, until: Infinity })
    return country
  } catch {
    // Offline, timeout, CSP: back off for a while.
    cache.set(ip, { country: null, until: Date.now() + RETRY_AFTER_MS })
    return null
  } finally {
    clearTimeout(timer)
    release()
  }
}

/** Country code (ISO 3166-1 alpha-2) for a public IP, or null. Never throws. */
export function countryOf(raw: string | null | undefined): Promise<string | null> {
  if (!raw || !ipFlagsEnabled()) return Promise.resolve(null)
  const ip = raw.trim().toLowerCase()
  if (!isPublicIp(ip)) return Promise.resolve(null)

  const hit = cache.get(ip)
  if (hit && (hit.country !== null || hit.until > Date.now())) return Promise.resolve(hit.country)

  const pending = inflight.get(ip)
  if (pending) return pending
  const p = fetchCountry(ip).finally(() => inflight.delete(ip))
  inflight.set(ip, p)
  return p
}

/** Synchronous cache peek, so already-known flags render without a flash. */
export function cachedCountry(raw: string | null | undefined): string | null {
  if (!raw) return null
  return cache.get(raw.trim().toLowerCase())?.country ?? null
}

// ---------- display helpers ----------

export function flagEmoji(cc: string): string {
  return String.fromCodePoint(...[...cc.toUpperCase()].map((ch) => 0x1f1e6 + ch.charCodeAt(0) - 65))
}

let windowsCache: boolean | null = null
/** Windows does not render regional-indicator emoji as flags. */
export function isWindows(): boolean {
  if (windowsCache !== null) return windowsCache
  try {
    windowsCache = isTauri() ? platform() === 'windows' : /Windows/i.test(navigator.userAgent)
  } catch {
    windowsCache = /Windows/i.test(navigator.userAgent)
  }
  return windowsCache
}

const namesCache = new Map<string, Intl.DisplayNames | null>()
export function countryName(cc: string, locale: string): string {
  let dn = namesCache.get(locale)
  if (dn === undefined) {
    try {
      dn = new Intl.DisplayNames([locale], { type: 'region' })
    } catch {
      dn = null
    }
    namesCache.set(locale, dn)
  }
  return dn?.of(cc) ?? cc
}
