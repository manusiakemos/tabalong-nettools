const V4 = /^(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)(\.(25[0-5]|2[0-4]\d|1\d\d|[1-9]?\d)){3}$/

export function isIpv4(s: string): boolean {
  return V4.test(s)
}

export function isIpv6(s: string): boolean {
  if (!s.includes(':')) return false
  try {
    // URL parser validates IPv6 literals
    new URL(`http://[${s}]/`)
    return true
  } catch {
    return false
  }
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
