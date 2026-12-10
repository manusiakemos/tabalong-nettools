import type { Server } from './ipc'
import { toCsv } from './report'

const CSV_COLUMNS = ['name', 'host', 'port', 'group', 'tags', 'notes'] as const

export function serversToJson(list: Server[]): string {
  return (
    JSON.stringify(
      // sshCredentialId is local to this device (keychain), so it is not exported.
      list.map(({ name, host, port, group, tags, notes, sshUser }) => ({
        name,
        host,
        port: port ?? null,
        group,
        tags,
        notes,
        ...(sshUser ? { sshUser } : {}),
      })),
      null,
      2,
    ) + '\n'
  )
}

export function serversToCsv(list: Server[]): string {
  return toCsv(
    [...CSV_COLUMNS],
    list.map((s) => [s.name, s.host, s.port ?? '', s.group, s.tags.join(';'), s.notes]),
  )
}

function normalize(raw: Record<string, unknown>, index: number): Server | null {
  const str = (v: unknown) => (v === null || v === undefined ? '' : String(v)).trim()
  const host = str(raw.host)
  if (!host) return null
  const portNum = Number(str(raw.port))
  const tagsRaw = raw.tags
  const tags = Array.isArray(tagsRaw)
    ? tagsRaw.map((x) => String(x).trim()).filter(Boolean)
    : str(tagsRaw)
        .split(/[;,|]/)
        .map((x) => x.trim())
        .filter(Boolean)
  return {
    id: '',
    name: str(raw.name) || host,
    host,
    port: Number.isInteger(portNum) && portNum >= 1 && portNum <= 65535 ? portNum : null,
    group: str(raw.group),
    tags,
    notes: str(raw.notes),
    sshUser: str(raw.sshUser) || null,
    sortOrder: index,
  }
}

/** RFC 4180-ish CSV parser (quotes, escaped quotes, CRLF). */
export function parseCsv(text: string): string[][] {
  const rows: string[][] = []
  let row: string[] = []
  let cell = ''
  let quoted = false
  for (let i = 0; i < text.length; i++) {
    const c = text[i]
    if (quoted) {
      if (c === '"') {
        if (text[i + 1] === '"') {
          cell += '"'
          i++
        } else quoted = false
      } else cell += c
    } else if (c === '"') quoted = true
    else if (c === ',') {
      row.push(cell)
      cell = ''
    } else if (c === '\n' || c === '\r') {
      if (c === '\r' && text[i + 1] === '\n') i++
      row.push(cell)
      rows.push(row)
      row = []
      cell = ''
    } else cell += c
  }
  if (cell || row.length) {
    row.push(cell)
    rows.push(row)
  }
  return rows.filter((r) => r.some((c) => c.trim() !== ''))
}

export function parseServersFile(name: string, text: string): Server[] {
  const trimmed = text.replace(/^﻿/, '').trim()
  let records: Record<string, unknown>[]
  if (name.toLowerCase().endsWith('.json') || trimmed.startsWith('[') || trimmed.startsWith('{')) {
    const data = JSON.parse(trimmed)
    const arr = Array.isArray(data) ? data : Array.isArray(data?.servers) ? data.servers : null
    if (!arr) throw new Error('JSON must be an array of servers')
    records = arr
  } else {
    const rows = parseCsv(trimmed)
    if (rows.length < 2) throw new Error('CSV has no rows')
    const header = rows[0].map((h) => h.trim().toLowerCase())
    if (!header.includes('host')) throw new Error('CSV needs a "host" column')
    records = rows.slice(1).map((r) => Object.fromEntries(header.map((h, i) => [h, r[i] ?? ''])))
  }
  const out = records.map((r, i) => normalize(r, i)).filter((s): s is Server => s !== null)
  if (!out.length) throw new Error('No servers found')
  return out
}
