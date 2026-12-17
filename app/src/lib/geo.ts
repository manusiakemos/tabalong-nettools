/**
 * Optional country lookup for public IP addresses via https://api.country.is.
 *
 * Privacy rules:
 * - only strictly valid, publicly routable IP literals are ever sent (never
 *   hostnames, private, loopback, link-local, CGNAT, multicast, or reserved
 *   ranges; for IPv6 only global unicast 2000::/3 minus special blocks);
 * - nothing is sent when the `ipFlags` setting is off or outside the Tauri app.
 */
import { platform } from '@tauri-apps/plugin-os'
import flagFontUrl from 'country-flag-emoji-polyfill/dist/TwemojiCountryFlags.woff2?url'
import { shallowRef } from 'vue'
import { isTauri } from './ipc'
import { isIpv4, parseIpv6 } from './net'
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

/**
 * IPv6 policy: only global unicast 2000::/3 is ever sent, minus special-purpose
 * blocks inside it. Everything else (loopback, link-local, site-local fec0::/10,
 * ULA, multicast, IPv4-mapped/compatible, NAT64 64:ff9b::/96 and 64:ff9b:1::/48)
 * falls outside 2000::/3 and is rejected by the first check.
 */
function isPublicIpv6(ip: string): boolean {
  const x = parseIpv6(ip)
  if (!x) return false
  const [a, b] = x
  if ((a & 0xe000) !== 0x2000) return false // not 2000::/3 global unicast
  if (a === 0x2001 && b < 0x0200) return false // 2001::/23 IANA special-purpose, incl. Teredo 2001::/32
  if (a === 0x2001 && b === 0x0db8) return false // 2001:db8::/32 documentation
  if (a === 0x2002) return false // 2002::/16 6to4
  if (a === 0x3fff && b < 0x1000) return false // 3fff::/20 documentation (RFC 9637)
  return true
}

/** True only for literal, publicly routable IPv4/IPv6 addresses. Hostnames return false. */
export function isPublicIp(raw: string | null | undefined): boolean {
  if (!raw) return false
  // Strict literals only: no surrounding whitespace, brackets, zone ids, ports or paths.
  const ip = raw
  if (ip !== ip.trim()) return false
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
  if (!isPublicIp(raw)) return Promise.resolve(null)
  const ip = raw.toLowerCase()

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

/**
 * Segoe UI Emoji has no flag glyphs, so Windows draws flags with a bundled
 * Twemoji font that covers only the regional-indicator letters. It is added
 * through the FontFace API rather than an injected <style>, which the CSP nonce
 * Tauri adds to style-src would block. Until it loads, IpFlag shows the code.
 */
export const FLAG_FONT_STACK = '"Twemoji Country Flags", "Segoe UI Emoji", sans-serif'
export const flagFontReady = shallowRef(false)
let flagFontRequested = false

export function loadFlagFont(): void {
  if (flagFontRequested || typeof FontFace === 'undefined') return
  flagFontRequested = true
  const face = new FontFace('Twemoji Country Flags', `url("${flagFontUrl}") format('woff2')`, {
    unicodeRange: 'U+1F1E6-1F1FF',
    display: 'swap',
  })
  document.fonts.add(face)
  face.load().then(
    () => (flagFontReady.value = true),
    () => {
      // Missing or blocked font: keep the country-code badge.
      document.fonts.delete(face)
    },
  )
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
