/**
 * The DevOps assistant on the AI screen: the model reads and edits My Server
 * List and runs shell commands over SSH on saved servers, one or many at a
 * time (by group, tag or name).
 *
 * Every call gets a card. Reading the list and read-only commands run right
 * away; adding, changing or removing a server and every other command wait
 * for the user's approval (one approval per batch). Commands log in with each
 * server's saved SSH credential (`server_exec`): the model never sees a
 * password or key, and cannot create one.
 */
import { ref, type Ref } from 'vue'
import { i18n } from '@/i18n'
import { isReadOnly, isRisky, tail, type AiAgent, type AiAgentIo, type AiTargetRun, type AiToolRun } from './ai'
import { errorMessage, stripAnsi } from './format'
import {
  serverExec,
  sshExecCancel,
  sshHostkeyReply,
  type AiToolCall,
  type AiToolSpec,
  type ExecOutput,
  type HostKeyPrompt,
  type Server,
  type SshCredential,
} from './ipc'
import { emptyServer, useServersStore } from '@/stores/servers'
import { useSshStore } from '@/stores/ssh'

export const LIST_SERVERS = 'list_servers'
export const ADD_SERVER = 'add_server'
export const UPDATE_SERVER = 'update_server'
export const REMOVE_SERVER = 'remove_server'
export const RUN_ON_SERVERS = 'run_on_servers'

/** servers that run at the same time */
const CONCURRENCY = 4
/** servers per run_on_servers call */
const MAX_TARGETS = 50
/** characters of output sent to the model for one run, shared by its servers */
const RESULT_BUDGET = 12_000
/** lines of list_servers output */
const MAX_LIST = 200
const DEFAULT_AUTO_TIMEOUT_SEC = 30
const DEFAULT_APPROVED_TIMEOUT_SEC = 600
const MAX_TIMEOUT_SEC = 3600

const SERVER_FIELDS = {
  name: { type: 'string', description: 'Display name.' },
  host: { type: 'string', description: 'Host name or IP address.' },
  port: {
    type: 'integer',
    description: 'SSH port when the server has an SSH login, else the main service port. Leave out for 22. 0 removes it (update_server).',
  },
  group: { type: 'string', description: 'Group name, e.g. "Proxmox". Empty string removes it (update_server).' },
  tags: { type: 'array', items: { type: 'string' }, description: 'Tags (replaces all tags on update_server).' },
  notes: { type: 'string', description: 'Free notes. Never put passwords or keys here.' },
  sshUser: { type: 'string', description: "SSH user name; leave out to use the credential's user." },
  credential: {
    type: 'string',
    description: 'Label of a saved SSH credential (see list_servers). Passwords and keys cannot be given here. Empty string removes it (update_server).',
  },
}

const SPECS: AiToolSpec[] = [
  {
    name: LIST_SERVERS,
    description:
      "List the user's saved servers (My Server List): id, name, host, port, group, tags, SSH login and notes, plus the saved SSH " +
      'credentials that can be assigned and the groups. Reads local data only and runs without asking.',
    parameters: {
      type: 'object',
      properties: {
        group: { type: 'string', description: 'Only this group (case-insensitive).' },
        query: { type: 'string', description: 'Only servers whose name, host, tags or notes contain this text.' },
      },
    },
  },
  {
    name: ADD_SERVER,
    description: 'Add a server to My Server List. The user sees the fields and approves first.',
    parameters: { type: 'object', properties: SERVER_FIELDS, required: ['name', 'host'] },
  },
  {
    name: UPDATE_SERVER,
    description: 'Change fields of a saved server; only the fields given change. The user approves first.',
    parameters: {
      type: 'object',
      properties: { server: { type: 'string', description: 'Id, exact name or host of the server.' }, ...SERVER_FIELDS },
      required: ['server'],
    },
  },
  {
    name: REMOVE_SERVER,
    description: 'Remove a server from My Server List (its saved credential stays). The user approves first.',
    parameters: {
      type: 'object',
      properties: { server: { type: 'string', description: 'Id, exact name or host of the server.' } },
      required: ['server'],
    },
  },
  {
    name: RUN_ON_SERVERS,
    description:
      'Run one shell command over SSH on one or more saved servers and get exit code, stdout and stderr per server. ' +
      'Choose servers with `servers` (ids or names), `group`, `tag`, or `all`; when several are given a server must match all of them. ' +
      `Each server logs in with its saved SSH user and credential, runs the command without a TTY in a fresh non-interactive shell, ` +
      `and disconnects; up to ${CONCURRENCY} servers run at the same time, at most ${MAX_TARGETS} per call. Servers without a saved ` +
      "credential are skipped. Read-only commands run immediately; anything else waits for the user's approval of the whole batch.",
    parameters: {
      type: 'object',
      properties: {
        command: { type: 'string', description: 'The shell command to run on every chosen server.' },
        reason: { type: 'string', description: 'One short sentence: why this command is needed.' },
        servers: { type: 'array', items: { type: 'string' }, description: 'Server ids or exact names.' },
        group: { type: 'string', description: 'Every server of this group (case-insensitive).' },
        tag: { type: 'string', description: 'Every server with this tag (case-insensitive).' },
        all: { type: 'boolean', description: 'Every saved server.' },
        timeoutSec: {
          type: 'integer',
          description: `Seconds before the command is stopped on a server (default ${DEFAULT_AUTO_TIMEOUT_SEC} for read-only, ${DEFAULT_APPROVED_TIMEOUT_SEC} otherwise, max ${MAX_TIMEOUT_SEC}).`,
        },
      },
      required: ['command'],
    },
  },
]

const t = (key: string, named?: Record<string, unknown>) => (named ? i18n.global.t(key, named) : i18n.global.t(key))

// ---------- argument helpers ----------

function str(v: unknown): string | undefined {
  return typeof v === 'string' ? v.trim() : undefined
}

function strList(v: unknown): string[] | undefined {
  if (Array.isArray(v)) return v.filter((x): x is string => typeof x === 'string').map((x) => x.trim()).filter(Boolean)
  if (typeof v === 'string') return v.split(',').map((x) => x.trim()).filter(Boolean)
  return undefined
}

function int(v: unknown): number | undefined {
  const n = typeof v === 'string' && v.trim() ? Number(v) : v
  return typeof n === 'number' && Number.isInteger(n) ? n : undefined
}

const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase()

/** Finds a server by id, then exact name, then host (case-insensitive). */
export function findServer(list: Server[], ref: string): Server | 'ambiguous' | null {
  const byId = list.find((s) => s.id === ref)
  if (byId) return byId
  for (const field of ['name', 'host'] as const) {
    const hits = list.filter((s) => same(s[field], ref))
    if (hits.length > 1) return 'ambiguous'
    if (hits.length === 1) return hits[0]
  }
  return null
}

/** The servers a run_on_servers call names; every filter given must match. */
export function pickTargets(list: Server[], args: Record<string, unknown>): { servers: Server[]; error?: string } {
  const names = strList(args.servers) ?? []
  const group = str(args.group)
  const tag = str(args.tag)
  if (!names.length && !group && !tag && args.all !== true) {
    return { servers: [], error: 'choose the servers with servers, group, tag or all' }
  }
  let pool = list
  if (group) pool = pool.filter((s) => same(s.group, group))
  if (tag) pool = pool.filter((s) => s.tags.some((x) => same(x, tag)))
  if (names.length) {
    const picked: Server[] = []
    const missing: string[] = []
    for (const n of names) {
      const s = findServer(pool, n)
      if (s && s !== 'ambiguous') {
        if (!picked.includes(s)) picked.push(s)
      } else missing.push(s === 'ambiguous' ? `${n} (several servers match; use the id)` : n)
    }
    if (missing.length) return { servers: [], error: `not found${group || tag ? ' with that group/tag' : ''}: ${missing.join(', ')}` }
    pool = picked
  }
  if (!pool.length) {
    const groups = [...new Set(list.map((s) => s.group).filter(Boolean))]
    return { servers: [], error: `no saved server matches. Groups: ${groups.join(', ') || '(none)'}` }
  }
  if (pool.length > MAX_TARGETS) return { servers: [], error: `${pool.length} servers match; at most ${MAX_TARGETS} per call` }
  return { servers: pool }
}

function findCredential(list: SshCredential[], ref: string): SshCredential | null {
  return list.find((c) => c.id === ref) ?? list.find((c) => same(c.label, ref)) ?? null
}

/** One server as a line for the model. */
function serverLine(s: Server, creds: SshCredential[]): string {
  const cred = s.sshCredentialId ? creds.find((c) => c.id === s.sshCredentialId) : undefined
  const ssh = cred
    ? `${s.sshUser || cred.username}@${s.host}:${s.port ?? 22} (credential "${cred.label}")`
    : 'not set up (no saved credential)'
  const parts = [`id: ${s.id}`, `name: ${s.name}`, `host: ${s.host}`]
  if (s.port) parts.push(`port: ${s.port}`)
  parts.push(`group: ${s.group || '-'}`)
  if (s.tags.length) parts.push(`tags: ${s.tags.join(', ')}`)
  parts.push(`ssh: ${ssh}`)
  if (s.notes.trim()) parts.push(`notes: ${s.notes.trim().replace(/\s+/g, ' ').slice(0, 200)}`)
  return `- ${parts.join(' | ')}`
}

/** What one server printed, for the model; `max` characters per stream, the end kept. */
function execText(o: ExecOutput, max: number): string {
  const lines: string[] = []
  if (o.timedOut) lines.push('status: timed out and stopped; the command may have been cut off. Use a larger timeoutSec.')
  else if (o.cancelled) lines.push('status: stopped by the user')
  else if (o.exitCode !== null) lines.push(`exit_code: ${o.exitCode}`)
  else if (o.signal) lines.push(`signal: ${o.signal}`)
  const out = tail(stripAnsi(o.stdout), max)
  const err = tail(stripAnsi(o.stderr), max)
  if (out.text.trim()) lines.push(`stdout${out.cut || o.truncated ? ' (end only)' : ''}:\n${out.text.trimEnd()}`)
  if (err.text.trim()) lines.push(`stderr${err.cut ? ' (end only)' : ''}:\n${err.text.trimEnd()}`)
  if (!out.text.trim() && !err.text.trim()) lines.push('(no output)')
  return lines.join('\n')
}

export function runResultText(command: string, targets: AiTargetRun[]): string {
  const count = (st: AiTargetRun['status']) => targets.filter((x) => x.status === st).length
  const failed = targets.filter((x) => x.status === 'error' || (x.status === 'done' && x.output && (x.output.timedOut || x.output.exitCode !== 0))).length
  const ran = targets.filter((x) => x.output).length
  const max = Math.max(600, Math.floor(RESULT_BUDGET / Math.max(1, ran) / 2))
  const lines = [
    `command: ${command}`,
    `servers: ${targets.length} (finished ${count('done')}, failed ${failed}, skipped ${count('skipped')}, stopped ${count('cancelled') + count('queued')})`,
  ]
  for (const x of targets) {
    lines.push('', `## ${x.name} (${x.host})`)
    if (x.status === 'skipped') lines.push('skipped: no saved SSH credential; the user must choose one in My Server List')
    else if (x.status === 'error') lines.push(`error: ${x.error ?? 'unknown error'}`)
    else if (x.output) lines.push(execText(x.output, max))
    else lines.push('not run: stopped by the user')
  }
  return lines.join('\n')
}

// ---------- plans: what a call will do, decided when its card is built ----------

type Plan =
  | { kind: 'error'; message: string }
  | { kind: 'list'; group?: string; query?: string }
  | { kind: 'add'; server: Server }
  | { kind: 'update'; id: string; patch: Partial<Server> }
  | { kind: 'remove'; id: string }
  | { kind: 'run'; command: string; timeoutMs: number }

const FIELD_LABEL: Record<string, string> = {
  name: 'servers.name',
  host: 'servers.host',
  port: 'servers.port',
  group: 'servers.group',
  tags: 'servers.tags',
  notes: 'servers.notes',
  sshUser: 'servers.sshUser',
  sshCredentialId: 'servers.sshCredential',
}

/** The fields a call sets; `clear` lets '' and port 0 remove a value (update). */
function serverPatch(args: Record<string, unknown>, creds: SshCredential[], clear: boolean): Partial<Server> | string {
  const patch: Partial<Server> = {}
  for (const key of ['name', 'host', 'group', 'notes', 'sshUser'] as const) {
    const v = str(args[key])
    if (v === undefined) continue
    if (!v && (key === 'name' || key === 'host')) return `${key} cannot be empty`
    if (v || clear) patch[key] = v
  }
  const port = int(args.port)
  if (args.port !== undefined && args.port !== null) {
    if (port === undefined || port < 0 || port > 65535 || (port === 0 && !clear)) return 'port must be 1-65535'
    patch.port = port === 0 ? null : port
  }
  const tags = strList(args.tags)
  if (tags) patch.tags = tags
  const credRef = str(args.credential)
  if (credRef !== undefined) {
    if (!credRef) {
      if (clear) patch.sshCredentialId = null
    } else {
      const cred = findCredential(creds, credRef)
      if (!cred) {
        const labels = creds.map((c) => `"${c.label}"`).join(', ')
        return `no saved SSH credential "${credRef}". Saved: ${labels || '(none; the user saves one in the SSH tool)'}`
      }
      patch.sshCredentialId = cred.id
    }
  }
  return patch
}

function fieldValue(key: string, v: unknown, creds: SshCredential[]): string {
  if (v === null || v === undefined || v === '') return '-'
  if (key === 'tags') return (v as string[]).join(', ') || '-'
  if (key === 'sshCredentialId') return creds.find((c) => c.id === v)?.label ?? String(v)
  return String(v)
}

function fieldsOf(patch: Partial<Server>, creds: SshCredential[], before?: Server) {
  return Object.entries(patch)
    .filter(([key]) => key in FIELD_LABEL)
    .map(([key, v]) => ({
      label: t(FIELD_LABEL[key]),
      value: before
        ? `${fieldValue(key, before[key as keyof Server], creds)} → ${fieldValue(key, v, creds)}`
        : fieldValue(key, v, creds),
    }))
}

// ---------- the agent ----------

export interface DevopsAgent extends AiAgent {
  /** host key question shown to the user (one at a time) */
  hostKey: Ref<HostKeyPrompt | null>
  replyHostKey: (accept: boolean, remember: boolean) => Promise<void>
}

export function createDevopsAgent(): DevopsAgent {
  const servers = useServersStore()
  const ssh = useSshStore()
  const plans = new Map<string, Plan>()
  /** exec ids running now */
  const running = new Set<string>()
  const hostKey = ref<HostKeyPrompt | null>(null)
  const hostKeyQueue: { execId: string; prompt: HostKeyPrompt }[] = []
  let shown: { execId: string; prompt: HostKeyPrompt } | null = null

  function showNextHostKey() {
    if (shown) return
    shown = hostKeyQueue.shift() ?? null
    hostKey.value = shown?.prompt ?? null
  }

  function askHostKey(execId: string, prompt: HostKeyPrompt) {
    hostKeyQueue.push({ execId, prompt })
    showNextHostKey()
  }

  /** The command on this server ended: its question (if any) is no longer waited for. */
  function dropHostKey(execId: string) {
    for (let i = hostKeyQueue.length - 1; i >= 0; i--) if (hostKeyQueue[i].execId === execId) hostKeyQueue.splice(i, 1)
    if (shown?.execId === execId) {
      shown = null
      hostKey.value = null
      showNextHostKey()
    }
  }

  async function replyHostKey(accept: boolean, remember: boolean) {
    const answered = shown
    shown = null
    hostKey.value = null
    if (answered) {
      // Answer exactly the key that was shown; the backend rejects any other.
      await sshHostkeyReply(answered.execId, answered.prompt.fingerprint, accept, remember).catch(() => {})
    }
    showNextHostKey()
  }

  function describe(call: AiToolCall): AiToolRun {
    const args = call.arguments ?? {}
    const run: AiToolRun = { call, command: '', reason: str(args.reason) ?? '', auto: false, status: 'queued', title: call.name }
    const fail = (message: string) => {
      plans.set(call.id, { kind: 'error', message })
      return run
    }
    const creds = ssh.credentials
    switch (call.name) {
      case LIST_SERVERS: {
        const group = str(args.group) || undefined
        const query = str(args.query) || undefined
        run.title = t('ai.devops.listTitle')
        run.auto = true
        run.fields = [group && { label: t('servers.group'), value: group }, query && { label: t('common.search'), value: query }].filter(
          (f): f is { label: string; value: string } => !!f,
        )
        plans.set(call.id, { kind: 'list', group, query })
        return run
      }
      case ADD_SERVER: {
        run.title = t('ai.devops.addTitle')
        run.approveLabel = t('common.save')
        const patch = serverPatch(args, creds, false)
        if (typeof patch === 'string') return fail(patch)
        if (!patch.name || !patch.host) return fail('name and host are required')
        const dup = servers.list.find((s) => same(s.name, patch.name!) && same(s.host, patch.host!))
        if (dup) return fail(`a server named "${dup.name}" with host ${dup.host} already exists (id ${dup.id}); use update_server`)
        const server: Server = { ...emptyServer(), ...patch }
        run.fields = fieldsOf(patch, creds)
        plans.set(call.id, { kind: 'add', server })
        return run
      }
      case UPDATE_SERVER:
      case REMOVE_SERVER: {
        const remove = call.name === REMOVE_SERVER
        run.title = remove ? t('ai.devops.removeTitle') : t('ai.devops.updateTitle')
        run.approveLabel = remove ? t('common.delete') : t('common.save')
        run.danger = remove
        const ref = str(args.server) ?? ''
        const found = ref ? findServer(servers.list, ref) : null
        if (found === 'ambiguous') return fail(`several servers match "${ref}"; use the id from list_servers`)
        if (!found) return fail(`no saved server "${ref}"; call list_servers to see the ids`)
        if (remove) {
          run.fields = [
            { label: t('servers.name'), value: found.name },
            { label: t('servers.host'), value: found.host },
          ]
          plans.set(call.id, { kind: 'remove', id: found.id })
          return run
        }
        const patch = serverPatch(args, creds, true)
        if (typeof patch === 'string') return fail(patch)
        // '' and null both mean "not set"
        const norm = (v: unknown) => JSON.stringify(v === '' || v === undefined ? null : v)
        const changed = Object.fromEntries(
          Object.entries(patch).filter(([k, v]) => norm(found[k as keyof Server]) !== norm(v)),
        ) as Partial<Server>
        if (!Object.keys(changed).length) return fail('nothing to change: the server already has these values')
        run.fields = [{ label: t('servers.name'), value: found.name }, ...fieldsOf(changed, creds, found)]
        plans.set(call.id, { kind: 'update', id: found.id, patch: changed })
        return run
      }
      case RUN_ON_SERVERS: {
        const command = typeof args.command === 'string' ? args.command.trim() : ''
        run.command = command
        run.approveLabel = t('ai.tool.run')
        if (!command) {
          run.title = t('ai.devops.runTitle', { n: 0 })
          return fail('the command argument is missing')
        }
        const picked = pickTargets(servers.list, args)
        run.title = t('ai.devops.runTitle', { n: picked.servers.length })
        if (picked.error) return fail(picked.error)
        run.auto = isReadOnly(command) && !isRisky(command)
        run.danger = isRisky(command)
        run.targets = picked.servers.map((s) => ({
          serverId: s.id,
          name: s.name,
          host: s.host,
          status: s.sshCredentialId ? 'queued' : 'skipped',
        }))
        const timeoutSec = int(args.timeoutSec)
        const sec = Math.min(MAX_TIMEOUT_SEC, Math.max(5, timeoutSec ?? (run.auto ? DEFAULT_AUTO_TIMEOUT_SEC : DEFAULT_APPROVED_TIMEOUT_SEC)))
        plans.set(call.id, { kind: 'run', command, timeoutMs: sec * 1000 })
        return run
      }
      default:
        return fail(`unknown tool ${call.name}`)
    }
  }

  async function listServers(plan: Extract<Plan, { kind: 'list' }>): Promise<{ text: string; count: number }> {
    await Promise.all([servers.load(), ssh.loadCredentials()])
    if (servers.error) throw new Error(servers.error)
    const creds = ssh.credentials
    const all = servers.list
    let list = all
    if (plan.group) list = list.filter((s) => same(s.group, plan.group!))
    if (plan.query) {
      const q = plan.query.toLowerCase()
      list = list.filter((s) => [s.name, s.host, s.notes, ...s.tags].some((x) => x.toLowerCase().includes(q)))
    }
    const groups = new Map<string, number>()
    for (const s of all) if (s.group) groups.set(s.group, (groups.get(s.group) ?? 0) + 1)
    const lines = [`servers: ${list.length} of ${all.length}${list.length > MAX_LIST ? ` (first ${MAX_LIST} shown)` : ''}`]
    for (const s of list.slice(0, MAX_LIST)) lines.push(serverLine(s, creds))
    lines.push(
      '',
      `groups: ${[...groups].map(([g, n]) => `${g} (${n})`).join(', ') || '(none)'}`,
      `saved SSH credentials: ${creds.map((c) => `"${c.label}" (user ${c.username}, ${c.kind})`).join(', ') || '(none; the user saves one in the SSH tool)'}`,
    )
    return { text: lines.join('\n'), count: list.length }
  }

  async function runTargets(run: AiToolRun, plan: Extract<Plan, { kind: 'run' }>, io: AiAgentIo) {
    // `run` is the chat's reactive copy: change targets through it so the card updates.
    const queue = (run.targets ?? []).filter((x) => x.status === 'queued')
    let next = 0
    const worker = async () => {
      while (next < queue.length) {
        const target = queue[next++]
        if (io.aborted()) {
          target.status = 'cancelled'
          continue
        }
        target.status = 'running'
        io.changed()
        const execId = crypto.randomUUID()
        running.add(execId)
        try {
          target.output = await serverExec(target.serverId, execId, plan.command, plan.timeoutMs, (p) => askHostKey(execId, p))
          target.status = target.output.cancelled ? 'cancelled' : 'done'
        } catch (e) {
          target.status = 'error'
          target.error = errorMessage(e)
        } finally {
          running.delete(execId)
          dropHostKey(execId)
          io.changed()
        }
      }
    }
    await Promise.all(Array.from({ length: Math.min(CONCURRENCY, queue.length) }, worker))
  }

  async function execute(run: AiToolRun, io: AiAgentIo) {
    const plan = plans.get(run.call.id)
    plans.delete(run.call.id)
    if (!plan || plan.kind === 'error') {
      run.status = 'error'
      run.error = plan?.kind === 'error' ? plan.message : 'unknown tool call'
      run.result = `Error: ${run.error}`
      return
    }
    if (plan.kind === 'run' && !(run.targets ?? []).some((x) => x.status === 'queued')) {
      run.status = 'error'
      run.error = t('ai.devops.noneReachable')
      run.result = `Not run: none of the chosen servers has a saved SSH credential.\n\n${runResultText(plan.command, run.targets ?? [])}`
      return
    }
    if (!run.auto && !(await io.approve())) return
    run.status = 'running'
    io.changed()
    try {
      switch (plan.kind) {
        case 'list': {
          const { text, count } = await listServers(plan)
          run.result = text
          run.fields = [...(run.fields ?? []), { label: t('ai.devops.found'), value: String(count) }]
          break
        }
        case 'add': {
          const saved = await servers.save(plan.server)
          run.result = `Added: ${serverLine(saved, ssh.credentials).slice(2)}`
          break
        }
        case 'update': {
          // fresh copy: the list may have changed since the card was built
          await servers.load()
          const current = servers.list.find((s) => s.id === plan.id)
          if (!current) throw new Error('the server was removed in the meantime')
          const saved = await servers.save({ ...current, ...plan.patch })
          run.result = `Updated: ${serverLine(saved, ssh.credentials).slice(2)}`
          break
        }
        case 'remove':
          await servers.remove(plan.id)
          run.result = `Removed server ${plan.id}.`
          break
        case 'run':
          await runTargets(run, plan, io)
          run.result = runResultText(plan.command, run.targets ?? [])
          break
      }
      run.status = io.aborted() ? 'cancelled' : 'done'
    } catch (e) {
      run.status = 'error'
      run.error = errorMessage(e)
      run.result = `Error: ${run.error}`
    }
  }

  function cancel() {
    for (const id of running) void sshExecCancel(id).catch(() => {})
    hostKeyQueue.length = 0
    shown = null
    hostKey.value = null
  }

  function context(): string {
    const groups = [...new Set(servers.list.map((s) => s.group).filter(Boolean))]
    const ready = servers.list.filter((s) => s.sshCredentialId).length
    return (
      `My Server List has ${servers.list.length} servers (${ready} with an SSH login)` +
      (groups.length ? `; groups: ${groups.join(', ')}.` : '.') +
      ' Call list_servers for the details.'
    )
  }

  return { specs: () => SPECS, describe, execute, cancel, context, hostKey, replyHostKey }
}
