/**
 * Turns a task result (params, items, summary) into a neutral report shape
 * that can be rendered as plain text, CSV, or PDF. Used by the tool screens
 * and by Recent Tasks so exports look the same everywhere.
 */
import { i18n } from '@/i18n'
import type {
  DnsItem,
  DnsSummary,
  HttpbenchItem,
  HttpbenchSummary,
  IpinfoItem,
  IpinfoSummary,
  ItemMap,
  LanscanItem,
  LanscanSummary,
  PingItem,
  PingSummary,
  PortscanItem,
  PortscanSummary,
  SpeedtestItem,
  SpeedtestPhase,
  SpeedtestSummary,
  SummaryMap,
  TaskKind,
  TaskStatus,
  SshSummary,
  TelnetSummary,
  TracerouteItem,
  TracerouteSummary,
  WhoisItem,
  WhoisSummary,
  WifiItem,
  WifiSummary,
} from './ipc'
import { fmtBytes, fmtDateTime, fmtDuration, fmtMbps, fmtMs, fmtPct, fmtRate } from './format'
import { countryName } from './geo'
import { coordinates, networkName, regionName } from './ipinfo'
import { freeIps, rangeLabel, toRanges } from './net'
import {
  WIFI_BANDS,
  adviceLines,
  bandLabel,
  blockLabel,
  channelAdvice,
  connectedNetwork,
  connectionOf,
  connectionPlace,
  connectionVerdict,
} from './wifi'

export interface Report {
  title: string
  meta: [string, string][]
  summary: [string, string][]
  columns: string[]
  rows: string[][]
  /** Free text appended after the table (whois raw text, telnet log). */
  text?: string
  /** columns holding text anyone nearby can choose (Wi-Fi names): never a CSV formula */
  untrustedColumns?: number[]
}

export interface ReportInput<K extends TaskKind = TaskKind> {
  kind: K
  target: string
  startedAt?: number | null
  status?: TaskStatus | null
  error?: string | null
  items: ItemMap[K][]
  summary: SummaryMap[K] | null
  text?: string
  /** stored `log` messages (Recent Tasks) */
  logs?: string[] | null
  /** stored result was cut short */
  truncated?: boolean | null
}

const t = (key: string, named?: Record<string, unknown>) =>
  named ? i18n.global.t(key, named) : i18n.global.t(key)

const dash = (v: unknown) => (v === null || v === undefined || v === '' ? '-' : String(v))

export function buildReport(input: ReportInput): Report {
  const r = buildToolReport(input)
  if (input.truncated) r.meta.push([t('report.note'), t('tasks.truncated')])
  if (input.logs?.length) {
    const logText = `${t('task.log')}:\n${input.logs.map((l) => `- ${l}`).join('\n')}`
    r.text = r.text ? `${logText}\n\n${r.text}` : logText
  }
  return r
}

function buildToolReport(input: ReportInput): Report {
  const meta: [string, string][] = [[t('report.target'), input.target || '-']]
  if (input.startedAt) meta.push([t('report.time'), fmtDateTime(input.startedAt)])
  if (input.status) meta.push([t('report.status'), t(`status.${input.status}`)])
  if (input.error) meta.push([t('report.error'), input.error])

  const base = { title: `Tabalong NetTools - ${t(`tools.${input.kind}.name`)}`, meta }

  switch (input.kind) {
    case 'ping': {
      const items = input.items as PingItem[]
      const s = input.summary as PingSummary | null
      return {
        ...base,
        summary: s
          ? [
              [t('ping.ip'), s.ip],
              [t('ping.method'), s.method.toUpperCase()],
              [t('ping.sent'), String(s.sent)],
              [t('ping.received'), String(s.received)],
              [t('ping.loss'), fmtPct(s.lossPct)],
              [t('ping.min'), fmtMs(s.minMs)],
              [t('ping.avg'), fmtMs(s.avgMs)],
              [t('ping.max'), fmtMs(s.maxMs)],
              [t('ping.jitter'), fmtMs(s.jitterMs)],
            ]
          : [],
        columns: [t('ping.seq'), t('ping.ip'), t('ping.method'), t('ping.rtt'), t('ping.ttl'), t('ping.bytes')],
        rows: items.map((i) => [
          String(i.seq),
          i.ip,
          i.method.toUpperCase(),
          i.ok ? fmtMs(i.rttMs) : i.note || t('ping.timeoutRow'),
          dash(i.ttl),
          dash(i.bytes),
        ]),
      }
    }
    case 'traceroute': {
      const items = input.items as TracerouteItem[]
      const s = input.summary as TracerouteSummary | null
      return {
        ...base,
        summary: s
          ? [
              [t('traceroute.destination'), s.ip],
              [t('traceroute.hops'), String(s.hops)],
              [t('traceroute.reached'), s.reached ? t('common.yes') : t('common.no')],
            ]
          : [],
        columns: [t('traceroute.hop'), t('traceroute.address'), t('traceroute.hostname'), t('traceroute.rtts')],
        rows: items.map((i) => [
          String(i.ttl),
          i.ip ?? '*',
          i.hostname ?? (i.ip ? '-' : '*'),
          i.rttsMs.map((r) => (r === null ? '*' : fmtMs(r))).join('  '),
        ]),
      }
    }
    case 'dns': {
      const items = input.items as DnsItem[]
      const s = input.summary as DnsSummary | null
      return {
        ...base,
        summary: s
          ? [
              [t('dns.resolver'), s.resolver],
              [t('dns.records'), String(s.count)],
              [t('dns.elapsed'), fmtMs(s.elapsedMs)],
            ]
          : [],
        columns: [t('dns.type'), t('dns.name'), t('dns.ttl'), t('dns.value')],
        rows: items.map((i) => [i.recordType, i.name, String(i.ttl), i.value]),
      }
    }
    case 'portscan': {
      const items = input.items as PortscanItem[]
      const s = input.summary as PortscanSummary | null
      return {
        ...base,
        summary: s
          ? [
              [t('portscan.ip'), s.ip],
              [t('portscan.scanned'), String(s.scanned)],
              [t('portscan.state.open'), String(s.open)],
              [t('portscan.state.closed'), String(s.closed)],
              [t('portscan.state.filtered'), String(s.filtered)],
              [t('portscan.openPorts'), s.openPorts?.length ? s.openPorts.join(', ') : '-'],
              [t('portscan.elapsed'), fmtDuration(s.elapsedMs)],
            ]
          : [],
        columns: [t('portscan.port'), t('portscan.stateLabel'), t('portscan.service'), t('portscan.rtt'), t('portscan.banner')],
        rows: mergeOpenPorts(items, s?.openPorts)
          .sort((a, b) => a.port - b.port)
          .map((i) => [String(i.port), t(`portscan.state.${i.state}`), dash(i.service), fmtMs(i.rttMs), dash(i.banner)]),
      }
    }
    case 'whois': {
      const items = input.items as WhoisItem[]
      const s = input.summary as WhoisSummary | null
      return {
        ...base,
        summary: s
          ? [
              [t('whois.registrar'), dash(s.registrar)],
              [t('whois.created'), dash(s.created)],
              [t('whois.updated'), dash(s.updated)],
              [t('whois.expires'), dash(s.expires)],
              [t('whois.nameServers'), s.nameServers.length ? s.nameServers.join(', ') : '-'],
              [t('whois.servers'), s.servers.length ? s.servers.join(' > ') : '-'],
            ]
          : [],
        columns: [],
        rows: [],
        text: items.map((i) => `### ${i.server}\n\n${i.text.trim()}`).join('\n\n'),
      }
    }
    case 'ipinfo': {
      const items = input.items as IpinfoItem[]
      const s = input.summary as IpinfoSummary | null
      const known = (rows: [string, string | null | undefined][]) =>
        rows.filter((r): r is [string, string] => typeof r[1] === 'string' && r[1] !== '')
      return {
        ...base,
        summary: [
          ...items.flatMap((i) =>
            known([
              [`IPv${i.version}`, i.ip],
              [t('ipinfo.country'), i.country ? countryName(i.country, i18n.global.locale.value) : dash(null)],
              [t('ipinfo.region'), regionName(i)],
              [t('ipinfo.city'), i.city],
              [t('ipinfo.network'), networkName(i)],
              [t('ipinfo.hostname'), i.hostname],
              [t('ipinfo.timeZone'), i.timeZone],
              [t('ipinfo.coordinates'), coordinates(i)],
            ]),
          ),
          ...(s?.local ?? []).map((l): [string, string] => [t('ipinfo.localIp', { name: l.name }), l.ip]),
        ],
        columns: [],
        rows: [],
      }
    }
    case 'telnet': {
      const s = input.summary as TelnetSummary | null
      return {
        ...base,
        summary: s
          ? [
              [t('telnet.bytesIn'), String(s.bytesIn)],
              [t('telnet.bytesOut'), String(s.bytesOut)],
              [t('telnet.duration'), fmtDuration(s.durationMs)],
            ]
          : [],
        columns: [],
        rows: [],
        text: input.text,
      }
    }
    case 'ssh': {
      const s = input.summary as SshSummary | null
      return {
        ...base,
        summary: s
          ? [
              [t('ssh.server'), `${s.ip}:${s.port}`],
              [t('ssh.username'), s.username],
              [t('ssh.authMethod'), t(`ssh.auth.${s.authMethod}`)],
              [t('ssh.hostKey'), s.hostKeyFingerprint],
              [t('ssh.serverVersion'), s.serverVersion || '-'],
              [t('telnet.bytesIn'), String(s.bytesIn)],
              [t('telnet.bytesOut'), String(s.bytesOut)],
              [t('telnet.duration'), fmtDuration(s.durationMs)],
            ]
          : [],
        columns: [],
        rows: [],
        text: input.text,
      }
    }
    case 'lanscan': {
      const items = input.items as LanscanItem[]
      const s = input.summary as LanscanSummary | null
      const free = s && input.status !== 'cancelled' ? freeIps(s, items) : null
      return {
        ...base,
        summary: s
          ? [
              [t('lanscan.subnet'), s.subnet],
              [t('lanscan.scanned'), String(s.scanned)],
              [t('lanscan.found'), String(s.found)],
              ...(s.interceptedPorts?.length
                ? [[t('lanscan.intercepted'), s.interceptedPorts.join(', ')] as [string, string]]
                : []),
              ...(free ? [[t('lanscan.freeTitle'), String(free.length)] as [string, string]] : []),
              [t('lanscan.elapsed'), fmtDuration(s.elapsedMs)],
            ]
          : [],
        text: free?.length
          ? [
              `${t('lanscan.freeTitle')}:`,
              ...(items.some((i) => !i.isSelf) ? [] : [t('lanscan.freeNobody')]),
              ...toRanges(free).map((r) => `  ${rangeLabel(r)}`),
              t('lanscan.freeNote'),
            ].join('\n')
          : undefined,
        columns: [t('lanscan.ip'), t('lanscan.hostname'), t('lanscan.mac'), t('lanscan.rtt'), t('lanscan.services')],
        rows: sortByIp(items).map((i) => [
          i.isSelf ? `${i.ip} (${t('lanscan.self')})` : i.ip,
          dash(i.hostname),
          dash(i.mac),
          fmtMs(i.rttMs),
          i.services.join(', ') || '-',
        ]),
      }
    }
    case 'wifi': {
      // Only the latest round is exported; it is also the only one history stores.
      const items = input.items as WifiItem[]
      const last = items[items.length - 1]
      const s = input.summary as WifiSummary | null
      const networks = last?.networks ?? []
      const me = connectedNetwork(last)
      const connection = last ? connectionOf(last) : null
      const mine = connection ?? s?.connected ?? null
      const name = (ssid: string | null) => ssid || t('wifi.hidden')
      const channels = last?.analysis?.channels ?? []
      const overlaps = last?.analysis?.overlaps ?? []
      const verdict = connection && connectionVerdict(connection, overlaps.length > 0, t)
      // Networks not seen this round are stale; `summary.networks` leaves them out too.
      const seen = networks.filter((n) => n.missed === 0)
      const lines: string[] = []
      if (overlaps.length) {
        const byId = new Map(networks.map((n) => [n.id, n]))
        lines.push(`${t('wifi.report.overlaps')}:`)
        for (const o of overlaps) {
          const n = byId.get(o.id)
          if (!n) continue
          lines.push(
            `  ${name(n.ssid)}${n.bssid ? ` (${n.bssid})` : ''}: ${t('wifi.channelN', { n: n.channel })}, ${n.rssiDbm} dBm, ` +
              `${t(`wifi.kind.${o.kind}`)}, ${t('wifi.overlapMhz', { n: o.overlapMhz })}, ${t(`wifi.severity.${o.severity}`)}` +
              (o.sameSsid ? `, ${t('wifi.sameSsid')}` : ''),
          )
        }
      }
      if (channels.length) {
        lines.push(`${t('wifi.report.channels')}:`)
        for (const band of WIFI_BANDS) {
          const list = channels.filter((c) => c.band === band)
          if (!list.length) continue
          const cells = list.map((c) => {
            const notes = [
              c.loadDbm === null ? t('wifi.free') : `${Math.round(c.loadDbm)} dBm`,
              t('wifi.aps', { n: c.aps }),
              ...(c.current ? [t('wifi.current')] : []),
              ...(c.best ? [t('wifi.best')] : []),
              ...(c.bestDfs ? [t('wifi.bestDfs')] : c.dfs ? ['DFS'] : []),
            ]
            return `    ${blockLabel(c)}: ${notes.join(', ')}`
          })
          lines.push(`  ${bandLabel(band)}`, ...cells)
        }
        const advice = adviceLines(channelAdvice(channels, me), t)
        if (advice.length) lines.push(`${t('wifi.report.advice')}:`, ...advice.map((a) => `  ${a}`))
      }
      return {
        ...base,
        summary: last
          ? [
              [t('wifi.report.networks'), String(seen.length)],
              [t('wifi.report.round'), String(s?.rounds ?? last.round)],
              [
                t('wifi.report.yours'),
                mine ? [name(mine.ssid), ...connectionPlace(mine, t)].join(', ') : t('wifi.report.none'),
              ],
              ...(connection && connection.rssiDbm !== null
                ? [[t('wifi.report.signal'), `${connection.rssiDbm} dBm`] as [string, string]]
                : []),
              ...(verdict
                ? [[t('wifi.report.quality'), `${verdict.title}. ${verdict.detail}`] as [string, string]]
                : []),
              ...(me
                ? [
                    [
                      t('wifi.report.strong'),
                      String(s?.overlaps ?? overlaps.filter((o) => o.severity !== 'low').length),
                    ] as [string, string],
                  ]
                : []),
            ]
          : [],
        columns: [
          'SSID',
          'BSSID',
          t('wifi.col.signal'),
          t('wifi.col.channel'),
          t('wifi.report.width'),
          t('wifi.col.band'),
          t('wifi.col.security'),
          'Wi-Fi',
          t('wifi.col.cochannel'),
          t('wifi.col.overlapping'),
        ],
        rows: [...seen]
          .sort((a, b) => b.rssiDbm - a.rssiDbm)
          .map((n) => [
            name(n.ssid),
            dash(n.bssid),
            `${n.rssiDbm} dBm`,
            String(n.channel),
            `${n.widthMhz} MHz`,
            bandLabel(n.band),
            dash(n.security),
            dash(n.generation),
            String(n.cochannel),
            String(n.overlapping),
          ]),
        untrustedColumns: [0],
        text: lines.length ? lines.join('\n') : undefined,
      }
    }
    case 'httpbench': {
      const items = input.items as HttpbenchItem[]
      const s = input.summary as HttpbenchSummary | null
      const lat = s?.latency
      const lines: string[] = []
      if (s?.statusCodes.length) {
        lines.push(`${t('httpbench.responses')}:`, ...s.statusCodes.map((c) => `  HTTP ${c.code}: ${c.count}`))
      }
      if (s && s.errors.total > 0) {
        lines.push(
          `${t('httpbench.errors')}:`,
          `  ${t('httpbench.errConnect')}: ${s.errors.connect}`,
          `  ${t('httpbench.errTimeout')}: ${s.errors.timeout}`,
          `  ${t('httpbench.errRead')}: ${s.errors.read}`,
        )
      }
      return {
        ...base,
        summary: s
          ? [
              ['URL', s.url],
              [t('httpbench.ip'), s.ip],
              [t('httpbench.connections'), String(s.connections)],
              [t('httpbench.elapsed'), fmtDuration(s.durationMs)],
              [t('httpbench.requests'), String(s.requests)],
              [t('httpbench.rps'), fmtRate(s.rps)],
              [t('httpbench.transfer'), `${fmtBytes(s.bytesPerSec)}/s`],
              [t('httpbench.avg'), fmtMs(lat?.avgMs)],
              [t('httpbench.stdev'), fmtMs(lat?.stdevMs)],
              [t('httpbench.maxLatency'), fmtMs(lat?.maxMs)],
              ['p50', fmtMs(lat?.p50Ms, 2)],
              ['p75', fmtMs(lat?.p75Ms, 2)],
              ['p90', fmtMs(lat?.p90Ms, 2)],
              ['p99', fmtMs(lat?.p99Ms, 2)],
              [t('httpbench.errors'), String(s.errors.total)],
              [t('httpbench.non2xx'), String(s.non2xx)],
            ]
          : [],
        columns: [t('httpbench.second'), t('httpbench.rps'), 'p50', 'p99', t('httpbench.errors')],
        rows: items.map((i) => [i.t.toFixed(1), fmtRate(i.rps), fmtMs(i.p50Ms), fmtMs(i.p99Ms), String(i.errors)]),
        text: lines.length ? lines.join('\n') : undefined,
      }
    }
    case 'speedtest': {
      const items = input.items as SpeedtestItem[]
      const s = input.summary as SpeedtestSummary | null
      return {
        ...base,
        summary: s ? speedtestSummary(s) : [],
        columns: [t('speedtest.phase'), t('speedtest.time'), t('speedtest.value'), t('speedtest.data'), t('speedtest.note')],
        rows: items.map((i) =>
          i.phase === 'ping'
            ? [t('speedtest.ping'), `#${i.seq}`, i.rttMs === null ? t('speedtest.noReply') : fmtMs(i.rttMs), '-', '-']
            : [
                t(`speedtest.${i.phase}`),
                `${i.t.toFixed(2)} s`,
                fmtMbps(i.mbps),
                fmtBytes(i.bytes),
                i.warmup ? t('speedtest.warmup') : '-',
              ],
        ),
      }
    }
  }
}

function speedtestSummary(s: SpeedtestSummary): [string, string][] {
  const rows: [string, string][] = [
    [t('speedtest.server'), dash(s.server)],
    [t('speedtest.protocol'), s.protocol === 'http' ? 'HTTP' : 'iperf3'],
    [t('speedtest.host'), dash(s.host)],
    [t('speedtest.ip'), dash(s.ip)],
  ]
  if (s.ping) {
    rows.push(
      [t('speedtest.pingMethod'), s.ping.method.toUpperCase()],
      [t('speedtest.replies'), `${s.ping.received}/${s.ping.sent}`],
      [t('ping.min'), fmtMs(s.ping.minMs)],
      [t('ping.avg'), fmtMs(s.ping.avgMs)],
      [t('ping.max'), fmtMs(s.ping.maxMs)],
      [t('ping.jitter'), fmtMs(s.ping.jitterMs)],
    )
  }
  const phase = (name: string, p: SpeedtestPhase) => {
    rows.push(
      [name, fmtMbps(p.mbps)],
      [t('speedtest.phaseData', { phase: name }), fmtBytes(p.bytes)],
      [t('speedtest.phaseDuration', { phase: name }), fmtDuration(p.durationMs)],
      [t('speedtest.phaseStreams', { phase: name }), String(p.streams)],
    )
    if (p.retransmits !== null && p.retransmits !== undefined) {
      rows.push([t('speedtest.retransmits', { phase: name }), String(p.retransmits)])
    }
    if (p.error) rows.push([t('speedtest.phaseError', { phase: name }), p.error])
  }
  if (s.download) phase(t('speedtest.download'), s.download)
  if (s.upload) phase(t('speedtest.upload'), s.upload)
  rows.push([t('speedtest.dataUsed'), fmtBytes(s.bytesTotal)])
  return rows
}

/** Add open ports known only from the summary (large scans stream open ports only). */
function mergeOpenPorts(items: PortscanItem[], openPorts: number[] | undefined): PortscanItem[] {
  if (!openPorts?.length) return [...items]
  const seen = new Set(items.map((i) => i.port))
  return [...items, ...openPorts.filter((p) => !seen.has(p)).map((port) => ({ port, state: 'open' as const }))]
}

export function sortByIp<T extends { ip: string }>(items: T[]): T[] {
  const key = (ip: string) =>
    ip.includes('.') ? ip.split('.').map((p) => p.padStart(3, '0')).join('.') : ip.toLowerCase()
  return [...items].sort((a, b) => key(a.ip).localeCompare(key(b.ip)))
}

// ---------- renderers ----------

function padTable(columns: string[], rows: string[][]): string {
  if (!columns.length) return ''
  const widths = columns.map((c, i) => Math.min(60, Math.max(c.length, ...rows.map((r) => (r[i] ?? '').length))))
  const line = (cells: string[]) =>
    cells
      .map((c, i) => (i === cells.length - 1 ? c : c.padEnd(widths[i])))
      .join('  ')
      .trimEnd()
  return [line(columns), widths.map((w) => '-'.repeat(w)).join('  '), ...rows.map(line)].join('\n')
}

export function reportToText(r: Report): string {
  const parts: string[] = [r.title, '']
  for (const [k, v] of r.meta) parts.push(`${k}: ${v}`)
  if (r.summary.length) {
    parts.push('', `${t('report.summary')}:`)
    for (const [k, v] of r.summary) parts.push(`  ${k}: ${v}`)
  }
  if (r.columns.length) {
    parts.push('', padTable(r.columns, r.rows))
  }
  if (r.text) parts.push('', r.text)
  return parts.join('\n').trimEnd() + '\n'
}

function csvCell(v: string): string {
  return /[",\n\r]/.test(v) ? `"${v.replace(/"/g, '""')}"` : v
}

export function toCsv(columns: string[], rows: (string | number | null | undefined)[][]): string {
  return [columns, ...rows].map((r) => r.map((c) => csvCell(c === null || c === undefined ? '' : String(c))).join(',')).join('\r\n') + '\r\n'
}

export function reportToCsv(r: Report): string {
  if (r.columns.length) {
    const rows = r.untrustedColumns
      ? r.rows.map((row) => row.map((c, i) => (r.untrustedColumns!.includes(i) && /^[=+\-@\t\r]/.test(c) ? `'${c}` : c)))
      : r.rows
    return toCsv(r.columns, rows)
  }
  // Tools without a table (whois, telnet): key/value rows
  const rows: string[][] = [...r.meta, ...r.summary]
  if (r.text) rows.push([t('report.output'), r.text])
  return toCsv([t('report.field'), t('report.value')], rows)
}

export async function reportToPdf(r: Report): Promise<Uint8Array> {
  const { jsPDF } = await import('jspdf')
  const doc = new jsPDF({ unit: 'pt', format: 'a4' })
  const margin = 40
  const pageW = doc.internal.pageSize.getWidth()
  const pageH = doc.internal.pageSize.getHeight()
  const maxW = pageW - margin * 2
  let y = margin

  const ensure = (h: number) => {
    if (y + h > pageH - margin) {
      doc.addPage()
      y = margin
    }
  }
  // jsPDF core fonts only cover Latin-1; replace anything else.
  const safe = (s: string) => s.replace(/[^\x09\x0a\x0d\x20-\x7e\xa0-\xff]/g, '?')

  doc.setFont('helvetica', 'bold')
  doc.setFontSize(14)
  doc.text(safe(r.title), margin, y)
  y += 22

  doc.setFont('helvetica', 'normal')
  doc.setFontSize(9.5)
  for (const [k, v] of r.meta) {
    const lines = doc.splitTextToSize(safe(`${k}: ${v}`), maxW) as string[]
    ensure(lines.length * 12)
    doc.text(lines, margin, y)
    y += lines.length * 12
  }

  if (r.summary.length) {
    y += 8
    ensure(16)
    doc.setFont('helvetica', 'bold')
    doc.text(safe(t('report.summary')), margin, y)
    y += 14
    doc.setFont('helvetica', 'normal')
    for (const [k, v] of r.summary) {
      const lines = doc.splitTextToSize(safe(`${k}: ${v}`), maxW) as string[]
      ensure(lines.length * 12)
      doc.text(lines, margin, y)
      y += lines.length * 12
    }
  }

  const mono = (text: string) => {
    doc.setFont('courier', 'normal')
    doc.setFontSize(8)
    const lines = doc.splitTextToSize(safe(text), maxW) as string[]
    for (const line of lines) {
      ensure(10)
      doc.text(line, margin, y)
      y += 10
    }
  }

  if (r.columns.length) {
    y += 10
    mono(padTable(r.columns, r.rows))
  }
  if (r.text) {
    y += 10
    mono(r.text)
  }

  const pages = doc.getNumberOfPages()
  for (let p = 1; p <= pages; p++) {
    doc.setPage(p)
    doc.setFont('helvetica', 'normal')
    doc.setFontSize(8)
    doc.setTextColor(120)
    doc.text(`${p} / ${pages}`, pageW - margin, pageH - 20, { align: 'right' })
  }
  return new Uint8Array(doc.output('arraybuffer'))
}
