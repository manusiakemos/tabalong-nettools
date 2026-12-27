const V4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/
const HEXTET = /^[0-9a-fA-F]{1,4}$/

export function isIpv4(s: string): boolean {
  return V4.test(s)
}

/**
 * Strict IPv6 literal parser (RFC 4291 text forms, no brackets, no zone id,
 * no prefix). Returns the 8 hextets, or null for anything that is not exactly
 * one valid address.
 */
export function parseIpv6(s: string): number[] | null {
  if (typeof s !== 'string' || s.length < 2 || s.length > 45) return null
  if (!/^[0-9a-fA-F:.]+$/.test(s)) return null

  // At most one "::"
  const dbl = s.indexOf('::')
  if (dbl !== -1 && s.indexOf('::', dbl + 1) !== -1) return null

  const splitGroups = (part: string): string[] | null => {
    if (part === '') return []
    const groups = part.split(':')
    // Empty group here means a stray single ':' (leading/trailing/":::")
    return groups.some((g) => g === '') ? null : groups
  }

  const head = splitGroups(dbl === -1 ? s : s.slice(0, dbl))
  const tail = dbl === -1 ? [] : splitGroups(s.slice(dbl + 2))
  if (!head || !tail) return null

  const groups = [...head, ...tail]
  const words: number[] = []
  for (let i = 0; i < groups.length; i++) {
    const g = groups[i]
    if (HEXTET.test(g)) {
      words.push(parseInt(g, 16))
    } else if (i === groups.length - 1 && (dbl === -1 || tail.length > 0) && isIpv4(g)) {
      // Embedded IPv4 only allowed as the very last group (never before a trailing "::")
      const o = g.split('.').map(Number)
      words.push((o[0] << 8) | o[1], (o[2] << 8) | o[3])
    } else {
      return null
    }
  }

  if (dbl === -1) return words.length === 8 ? words : null
  // With "::", an embedded IPv4 can only sit in the tail, so head groups are one word each.
  const headWords = head.length
  const fill = 8 - words.length
  if (fill < 1) return null // "::" must stand for at least one zero group
  return [...words.slice(0, headWords), ...Array<number>(fill).fill(0), ...words.slice(headWords)]
}

export function isIpv6(s: string): boolean {
  return parseIpv6(s) !== null
}

export function isIp(s: string): boolean {
  return isIpv4(s) || isIpv6(s)
}

export function isCidr(s: string): boolean {
  const [ip, prefix, ...rest] = s.split('/')
  if (rest.length || prefix === undefined || !/^\d{1,3}$/.test(prefix)) return false
  const p = Number(prefix)
  return (isIpv4(ip) && p <= 32) || (isIpv6(ip) && p <= 128)
}

const ipv4ToInt = (ip: string) => ip.split('.').reduce((n, o) => n * 256 + Number(o), 0)
const intToIpv4 = (n: number) => [n >>> 24, (n >>> 16) & 255, (n >>> 8) & 255, n & 255].join('.')

/** Largest subnet LAN Scan accepts (`lanscan::run` in netkit). */
export const LANSCAN_MIN_PREFIX = 20

/**
 * Host addresses of an IPv4 subnet, same rule as `netinfo::hosts` in netkit:
 * network and broadcast are left out for /30 and wider. Empty for anything that
 * is not an IPv4 CIDR of /20 or smaller (the LAN Scan limit).
 */
export function ipv4Hosts(cidr: string): string[] {
  const [ip, p] = cidr.split('/')
  const prefix = Number(p)
  if (!isCidr(cidr) || !isIpv4(ip) || prefix < LANSCAN_MIN_PREFIX) return []
  const size = 2 ** (32 - prefix)
  const base = Math.floor(ipv4ToInt(ip) / size) * size
  const first = prefix >= 31 ? base : base + 1
  const count = prefix >= 31 ? size : size - 2
  return Array.from({ length: count }, (_, i) => intToIpv4(first + i))
}

/**
 * Addresses of a scanned subnet that did not answer. `null` when the sweep was
 * stopped early: an address that was not probed is unknown, not free.
 */
export function freeIps(summary: { subnet: string; scanned: number }, items: { ip: string }[]): string[] | null {
  const all = ipv4Hosts(summary.subnet)
  if (!all.length || summary.scanned < all.length) return null
  const used = new Set(items.map((i) => i.ip))
  return all.filter((ip) => !used.has(ip))
}

export interface IpRange {
  start: string
  end: string
  ips: string[]
}

/** Groups IPv4 addresses (sorted ascending) into runs of consecutive ones. */
export function toRanges(ips: string[]): IpRange[] {
  const ranges: IpRange[] = []
  for (const ip of ips) {
    const last = ranges[ranges.length - 1]
    if (last && ipv4ToInt(ip) === ipv4ToInt(last.end) + 1) {
      last.end = ip
      last.ips.push(ip)
    } else {
      ranges.push({ start: ip, end: ip, ips: [ip] })
    }
  }
  return ranges
}

/** ASCII only: the PDF export cannot draw anything outside Latin-1. */
export function rangeLabel(r: IpRange): string {
  return r.start === r.end ? r.start : `${r.start} - ${r.end}`
}
