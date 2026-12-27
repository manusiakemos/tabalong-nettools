import { describe, expect, test } from 'bun:test'
import { ipv4Hosts } from '../src/lib/net'
import { describeSubnet, parseSubnet, splitCount, splitSubnet, type Subnet } from '../src/lib/subnet'

const subnet = (s: string) => {
  const r = parseSubnet(s)
  if (typeof r === 'string') throw new Error(`${s}: ${r}`)
  return r
}
const info = (s: string) => describeSubnet(subnet(s))

describe('parseSubnet', () => {
  test('prefix and netmask forms mean the same', () => {
    const want: Subnet = { version: 4, ip: 0xc0a8014dn, prefix: 26 }
    for (const s of ['192.168.1.77/26', ' 192.168.1.77 / 26 ', '192.168.1.77/255.255.255.192', '192.168.1.77 255.255.255.192']) {
      expect(parseSubnet(s)).toEqual(want)
    }
  })

  test('netmask limits', () => {
    expect(subnet('10.0.0.1/0.0.0.0').prefix).toBe(0)
    expect(subnet('10.0.0.1/255.255.255.255').prefix).toBe(32)
  })

  test('errors', () => {
    expect(parseSubnet('')).toBe('address')
    expect(parseSubnet('192.168.1')).toBe('address')
    expect(parseSubnet('192.168.1.256/24')).toBe('address')
    expect(parseSubnet('fe80::1%en0/64')).toBe('address')
    expect(parseSubnet('192.168.1.1')).toBe('missing')
    expect(parseSubnet('192.168.1.1/')).toBe('missing')
    expect(parseSubnet('192.168.1.1/33')).toBe('prefix')
    expect(parseSubnet('192.168.1.1/-1')).toBe('prefix')
    expect(parseSubnet('192.168.1.1/24/25')).toBe('prefix')
    expect(parseSubnet('2001:db8::/129')).toBe('prefix')
    expect(parseSubnet('2001:db8::/255.255.0.0')).toBe('prefix')
    expect(parseSubnet('192.168.1.1/255.0.255.0')).toBe('mask')
    expect(parseSubnet('192.168.1.1/0.0.0.255')).toBe('mask')
    expect(parseSubnet('192.168.1.1/255.255')).toBe('mask')
  })
})

describe('describeSubnet', () => {
  test('/26', () => {
    expect(info('192.168.1.77/26')).toEqual({
      version: 4,
      prefix: 26,
      address: '192.168.1.77',
      network: '192.168.1.64',
      cidr: '192.168.1.64/26',
      first: '192.168.1.65',
      last: '192.168.1.126',
      broadcast: '192.168.1.127',
      netmask: '255.255.255.192',
      wildcard: '0.0.0.63',
      full: null,
      total: 64n,
      usable: 62n,
      scope: 'private',
    })
  })

  test('/0', () => {
    expect(info('8.8.8.8/0')).toMatchObject({
      cidr: '0.0.0.0/0',
      first: '0.0.0.1',
      last: '255.255.255.254',
      broadcast: '255.255.255.255',
      netmask: '0.0.0.0',
      wildcard: '255.255.255.255',
      usable: 4294967294n,
    })
  })

  test('/31 and /32 have no broadcast', () => {
    expect(info('10.0.0.5/31')).toMatchObject({ first: '10.0.0.4', last: '10.0.0.5', broadcast: null, usable: 2n })
    expect(info('10.0.0.5/32')).toMatchObject({ first: '10.0.0.5', last: '10.0.0.5', broadcast: null, usable: 1n })
  })

  test('agrees with the LAN Scan host list', () => {
    for (const cidr of ['192.168.1.77/20', '192.168.1.77/24', '10.0.0.5/30', '10.0.0.5/31', '10.0.0.5/32']) {
      const hosts = ipv4Hosts(cidr)
      expect(info(cidr)).toMatchObject({ first: hosts[0], last: hosts.at(-1)!, usable: BigInt(hosts.length) })
    }
  })

  test('IPv6', () => {
    expect(info('2001:DB8:0:0:1:0:0:1/64')).toMatchObject({
      address: '2001:db8::1:0:0:1',
      cidr: '2001:db8::/64',
      first: '2001:db8::',
      last: '2001:db8::ffff:ffff:ffff:ffff',
      full: '2001:0db8:0000:0000:0000:0000:0000:0000',
      broadcast: null,
      netmask: null,
      total: 1n << 64n,
      usable: 1n << 64n,
    })
    expect(info('::/0')).toMatchObject({ cidr: '::/0', last: Array(8).fill('ffff').join(':') })
    // A single zero group is not shortened (RFC 5952).
    expect(info('2001:db8:0:1:1:1:1:1/128').address).toBe('2001:db8:0:1:1:1:1:1')
    expect(info('1::/16').address).toBe('1::')
  })

  test('scope', () => {
    const cases: Record<string, string> = {
      '172.31.255.255/24': 'private',
      '172.32.0.0/24': 'public',
      '100.64.0.1/24': 'cgnat',
      '100.128.0.1/24': 'public',
      '127.0.0.1/8': 'loopback',
      '169.254.1.1/16': 'linkLocal',
      '203.0.113.9/24': 'documentation',
      '239.1.1.1/32': 'multicast',
      '255.255.255.255/32': 'broadcast',
      '250.0.0.1/32': 'reserved',
      '8.8.8.8/24': 'public',
      'fd00::1/64': 'private',
      'fe80::1/64': 'linkLocal',
      '::1/128': 'loopback',
      '::ffff:192.0.2.1/128': 'mapped',
      '2001:db8::/32': 'documentation',
      '2606:4700::1/64': 'public',
      '4000::/8': 'reserved',
      '64:ff9b::1/128': 'nat64',
      '64:ff9b:1::1/64': 'nat64',
      '2001:2::1/64': 'benchmark',
      '2001::1/64': 'reserved',
      '2001:200::1/64': 'public',
      '2002::1/64': 'reserved',
    }
    for (const [cidr, scope] of Object.entries(cases)) expect([cidr, info(cidr).scope]).toEqual([cidr, scope])
  })
})

describe('splitSubnet', () => {
  test('/24 into /26, starting from the network address', () => {
    expect(splitSubnet(subnet('192.168.1.77/24'), 26, 256).map((s) => s.cidr)).toEqual([
      '192.168.1.0/26',
      '192.168.1.64/26',
      '192.168.1.128/26',
      '192.168.1.192/26',
    ])
  })

  test('a huge split only builds the rows asked for', () => {
    const s = subnet('10.0.0.0/8')
    expect(splitCount(s, 30)).toBe(4194304n)
    const rows = splitSubnet(s, 30, 256)
    expect(rows).toHaveLength(256)
    expect(rows[255].cidr).toBe('10.0.3.252/30')
    expect(splitSubnet(subnet('::/0'), 128, 3).map((r) => r.cidr)).toEqual(['::/128', '::1/128', '::2/128'])
  })
})
