/** Subnet calculator: pure arithmetic, nothing is sent and no task is started. */
import { isIpv4, parseIpv6 } from './net'

type Version = 4 | 6

export interface Subnet {
  version: Version
  /** the address as entered, host bits included */
  ip: bigint
  prefix: number
}

/** i18n key under `subnet.err` */
export type SubnetError = 'address' | 'missing' | 'prefix' | 'mask'

/** i18n key under `subnet.scopes` */
export type Scope =
  | 'private'
  | 'public'
  | 'cgnat'
  | 'loopback'
  | 'linkLocal'
  | 'multicast'
  | 'documentation'
  | 'benchmark'
  | 'reserved'
  | 'unspecified'
  | 'broadcast'
  | 'mapped'
  | 'nat64'

export interface SubnetInfo {
  version: Version
  prefix: number
  address: string
  network: string
  cidr: string
  /** first and last usable address */
  first: string
  last: string
  /** null for IPv6, and for /31 and /32 which have none */
  broadcast: string | null
  /** IPv4 only */
  netmask: string | null
  wildcard: string | null
  /** uncompressed network address, IPv6 only */
  full: string | null
  total: bigint
  usable: bigint
  /** of the address entered; a wide subnet can span several */
  scope: Scope
}

export const maxPrefix = (version: Version) => (version === 4 ? 32 : 128)

const v4ToBig = (s: string) => s.split('.').reduce((n, o) => n * 256n + BigInt(o), 0n)
const v6ToBig = (words: number[]) => words.reduce((n, w) => n * 65536n + BigInt(w), 0n)

const formatV4 = (n: bigint) => [24n, 16n, 8n, 0n].map((s) => (n >> s) & 255n).join('.')
const hextets = (n: bigint) => Array.from({ length: 8 }, (_, i) => ((n >> BigInt(112 - i * 16)) & 0xffffn).toString(16))

/** RFC 5952: the first longest run of two or more zero groups becomes "::". */
function formatV6(n: bigint): string {
  const groups = hextets(n)
  let start = -1
  let length = 1
  for (let i = 0; i < 8; i++) {
    let end = i
    while (end < 8 && groups[end] === '0') end++
    if (end - i > length) {
      start = i
      length = end - i
    }
  }
  if (start < 0) return groups.join(':')
  return `${groups.slice(0, start).join(':')}::${groups.slice(start + length).join(':')}`
}

const format = (version: Version, n: bigint) => (version === 4 ? formatV4(n) : formatV6(n))

/** Prefix length of a netmask, null when its one bits are not contiguous. */
function maskToPrefix(mask: string): number | null {
  const host = v4ToBig(mask) ^ 0xffffffffn
  if ((host & (host + 1n)) !== 0n) return null
  return host === 0n ? 32 : 32 - host.toString(2).length
}

/** Accepts `ip/prefix`, and for IPv4 also `ip/netmask` or `ip netmask`. */
export function parseSubnet(input: string): Subnet | SubnetError {
  const [address, size, ...rest] = input.trim().split(/\s*\/\s*|\s+/)
  const words = parseIpv6(address)
  if (!words && !isIpv4(address)) return 'address'
  if (!size) return 'missing'
  if (rest.length) return 'prefix'

  const version: Version = words ? 6 : 4
  const ip = words ? v6ToBig(words) : v4ToBig(address)
  if (version === 4 && size.includes('.')) {
    const prefix = isIpv4(size) ? maskToPrefix(size) : null
    return prefix === null ? 'mask' : { version, ip, prefix }
  }
  const prefix = Number(size)
  if (!/^\d{1,3}$/.test(size) || prefix > maxPrefix(version)) return 'prefix'
  return { version, ip, prefix }
}

const sizeOf = (version: Version, prefix: number) => 1n << BigInt(maxPrefix(version) - prefix)
const networkOf = (s: Subnet) => s.ip - (s.ip % sizeOf(s.version, s.prefix))

/** Special-purpose blocks (IANA registries); the first match wins. */
const SCOPES = (
  [
    ['0.0.0.0/32', 'unspecified'],
    ['0.0.0.0/8', 'reserved'],
    ['10.0.0.0/8', 'private'],
    ['172.16.0.0/12', 'private'],
    ['192.168.0.0/16', 'private'],
    ['100.64.0.0/10', 'cgnat'],
    ['127.0.0.0/8', 'loopback'],
    ['169.254.0.0/16', 'linkLocal'],
    ['192.0.0.0/24', 'reserved'],
    ['192.0.2.0/24', 'documentation'],
    ['198.51.100.0/24', 'documentation'],
    ['203.0.113.0/24', 'documentation'],
    ['198.18.0.0/15', 'benchmark'],
    ['224.0.0.0/4', 'multicast'],
    ['255.255.255.255/32', 'broadcast'],
    ['240.0.0.0/4', 'reserved'],
    ['0.0.0.0/0', 'public'],
    ['::/128', 'unspecified'],
    ['::1/128', 'loopback'],
    ['::ffff:0:0/96', 'mapped'],
    ['64:ff9b::/96', 'nat64'],
    ['64:ff9b:1::/48', 'nat64'],
    ['fc00::/7', 'private'],
    ['fe80::/10', 'linkLocal'],
    ['ff00::/8', 'multicast'],
    ['2001:db8::/32', 'documentation'],
    ['3fff::/20', 'documentation'],
    ['2001:2::/48', 'benchmark'],
    ['2001::/23', 'reserved'],
    ['2002::/16', 'reserved'],
    ['2000::/3', 'public'],
    ['::/0', 'reserved'],
  ] as [string, Scope][]
).map(([cidr, scope]) => ({ block: parseSubnet(cidr) as Subnet, scope }))

const scopeOf = (s: Subnet): Scope =>
  SCOPES.find(({ block }) => block.version === s.version && networkOf({ ...s, prefix: block.prefix }) === block.ip)!.scope

export function describeSubnet(s: Subnet): SubnetInfo {
  const { version, prefix } = s
  const total = sizeOf(version, prefix)
  const base = networkOf(s)
  const end = base + total - 1n
  // /31 (RFC 3021) and /32 have no network or broadcast address to leave out.
  const reserved = version === 4 && prefix <= 30 ? 1n : 0n
  const network = format(version, base)
  return {
    version,
    prefix,
    address: format(version, s.ip),
    network,
    cidr: `${network}/${prefix}`,
    first: format(version, base + reserved),
    last: format(version, end - reserved),
    broadcast: reserved ? formatV4(end) : null,
    netmask: version === 4 ? formatV4(0xffffffffn - (total - 1n)) : null,
    wildcard: version === 4 ? formatV4(total - 1n) : null,
    full: version === 6 ? hextets(base).map((g) => g.padStart(4, '0')).join(':') : null,
    total,
    usable: total - 2n * reserved,
    scope: scopeOf(s),
  }
}

/** Number of /`prefix` subnets inside `s`. */
export const splitCount = (s: Subnet, prefix: number) => 1n << BigInt(prefix - s.prefix)

/** The first `limit` /`prefix` subnets of `s`; a /8 holds millions of /30s. */
export function splitSubnet(s: Subnet, prefix: number, limit: number): SubnetInfo[] {
  const count = splitCount(s, prefix)
  const base = networkOf(s)
  const step = sizeOf(s.version, prefix)
  return Array.from({ length: count < BigInt(limit) ? Number(count) : limit }, (_, i) =>
    describeSubnet({ version: s.version, ip: base + BigInt(i) * step, prefix }),
  )
}
