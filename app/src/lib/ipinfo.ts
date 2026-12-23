/** Display helpers for My IP & IP Location, shared by the screen, Recent Tasks and exports. */
import type { IpinfoItem } from './ipc'

/** ISO 3166-2:ID. Other countries show their own code, e.g. "US-CA". */
const ID_PROVINCES: Record<string, string> = {
  AC: 'Aceh',
  BA: 'Bali',
  BB: 'Kepulauan Bangka Belitung',
  BE: 'Bengkulu',
  BT: 'Banten',
  GO: 'Gorontalo',
  JA: 'Jambi',
  JB: 'Jawa Barat',
  JI: 'Jawa Timur',
  JK: 'DKI Jakarta',
  JT: 'Jawa Tengah',
  KB: 'Kalimantan Barat',
  KI: 'Kalimantan Timur',
  KR: 'Kepulauan Riau',
  KS: 'Kalimantan Selatan',
  KT: 'Kalimantan Tengah',
  KU: 'Kalimantan Utara',
  LA: 'Lampung',
  MA: 'Maluku',
  MU: 'Maluku Utara',
  NB: 'Nusa Tenggara Barat',
  NT: 'Nusa Tenggara Timur',
  PA: 'Papua',
  PB: 'Papua Barat',
  PD: 'Papua Barat Daya',
  PE: 'Papua Pegunungan',
  PS: 'Papua Selatan',
  PT: 'Papua Tengah',
  RI: 'Riau',
  SA: 'Sulawesi Utara',
  SB: 'Sumatera Barat',
  SG: 'Sulawesi Tenggara',
  SN: 'Sulawesi Selatan',
  SR: 'Sulawesi Barat',
  SS: 'Sumatera Selatan',
  ST: 'Sulawesi Tengah',
  SU: 'Sumatera Utara',
  YO: 'DI Yogyakarta',
}

export function regionName(it: IpinfoItem): string | null {
  if (!it.region) return null
  if (it.country === 'ID' && ID_PROVINCES[it.region]) return ID_PROVINCES[it.region]
  return it.country ? `${it.country}-${it.region}` : it.region
}

/** "PT Telekomunikasi Indonesia (AS7713)" */
export function networkName(it: IpinfoItem): string | null {
  const asn = it.asn ? `AS${it.asn}` : null
  if (it.org && asn) return `${it.org} (${asn})`
  return it.org ?? asn
}

export function coordinates(it: IpinfoItem): string | null {
  if (typeof it.latitude !== 'number' || typeof it.longitude !== 'number') return null
  const radius = it.accuracyKm ? ` (± ${it.accuracyKm} km)` : ''
  return `${it.latitude.toFixed(2)}, ${it.longitude.toFixed(2)}${radius}`
}

const ERROR_CODES = { 'not-public': 'notPublic', 'rate-limited': 'rateLimited' } as const

/** Known backend error code as its i18n key under `ipinfo.err`. */
export function ipinfoError(error: string | null) {
  const code = error?.match(/^(not-public|rate-limited):/)?.[1]
  return code ? ERROR_CODES[code as keyof typeof ERROR_CODES] : null
}
