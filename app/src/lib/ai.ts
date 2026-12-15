/**
 * Prompts and text helpers for the BYOK AI assistant: markdown segments with
 * code blocks, risky shell command detection, and context trimming.
 */
import MarkdownIt from 'markdown-it'
import { i18n } from '@/i18n'
import { stripAnsi } from './format'
import type { AiToolCall, AiToolSpec, ExecOutput } from './ipc'

export type AiMode = 'ssh' | 'result' | 'general'

/** Text the user can attach to a question (terminal output, a tool result, ...). */
export interface AiContextSource {
  id: string
  label: string
  /** current text; empty = nothing to attach. Read reactive state here so the chip list updates. */
  get: () => string
  max: number
  /** keep the end (terminal output) instead of the start (reports) */
  fromEnd?: boolean
  /** attached unless the user turns it off */
  defaultOn?: boolean
  /** turn off after it was sent once (the model keeps it in the history) */
  once?: boolean
}

/** A command the model asked to run, and what happened to it. */
export interface AiToolRun {
  call: AiToolCall
  command: string
  reason: string
  /** read-only: ran without asking */
  auto: boolean
  /** queued: the answer is still streaming; pending: waiting for the user's approval */
  status: 'queued' | 'pending' | 'running' | 'done' | 'denied' | 'cancelled' | 'error'
  output?: ExecOutput
  error?: string
}

/** One chat turn as kept in memory. */
export interface AiMsg {
  role: 'user' | 'assistant' | 'tool'
  /** what the model receives (question plus attached context) */
  content: string
  /** what the user sees */
  display: string
  /** labels of the attached context */
  attached: string[]
  error?: string
  /** shown under an answer that stopped early or came back empty */
  notice?: string
  /** assistant: commands it asked to run */
  tools?: AiToolRun[]
  /** tool: the call this result answers */
  toolCallId?: string
  toolName?: string
}

/** Runs commands for the model (SSH exec on the open session). */
export interface AiCommandRunner {
  run: (command: string, execId: string) => Promise<ExecOutput>
  cancel: (execId: string) => void
}

export const RUN_COMMAND = 'run_command'

export const RUN_COMMAND_TOOL: AiToolSpec = {
  name: RUN_COMMAND,
  description:
    'Run a shell command on the connected server over SSH and get its exit code, stdout and stderr. ' +
    'Runs without a TTY in a fresh non-interactive shell, with a 30 second timeout. ' +
    "Read-only commands run immediately; anything else waits for the user's approval.",
  parameters: {
    type: 'object',
    properties: {
      command: { type: 'string', description: 'The shell command to run.' },
      reason: { type: 'string', description: 'One short sentence: why this command is needed.' },
    },
    required: ['command'],
  },
}

/** Upper bound for each output stream sent back to the model (characters, the end is kept). */
export const TOOL_OUTPUT_MAX = 6000

/** What the model receives for a command it asked to run. */
export function toolResultText(run: AiToolRun): string {
  if (run.status === 'denied') return 'The user declined to run this command. Ask or suggest an alternative.'
  if (run.status === 'cancelled') return 'Cancelled by the user before it finished.'
  if (run.status === 'error' || !run.output) return `Could not run the command: ${run.error ?? 'unknown error'}`
  const o = run.output
  const lines: string[] = []
  if (o.timedOut) lines.push('status: timed out (killed after 30 s); use a bounded variant (e.g. -c, -n, --no-pager)')
  else if (o.cancelled) lines.push('status: cancelled')
  else if (o.exitCode !== null) lines.push(`exit_code: ${o.exitCode}`)
  else if (o.signal) lines.push(`signal: ${o.signal}`)
  const out = tail(stripAnsi(o.stdout), TOOL_OUTPUT_MAX)
  const err = tail(stripAnsi(o.stderr), TOOL_OUTPUT_MAX)
  if (out.text.trim()) lines.push(`stdout${out.cut || o.truncated ? ' (end only)' : ''}:\n${out.text}`)
  if (err.text.trim()) lines.push(`stderr${err.cut ? ' (end only)' : ''}:\n${err.text}`)
  if (!out.text.trim() && !err.text.trim()) lines.push('(no output)')
  return lines.join('\n')
}

/** Upper bounds for context attached to a question (characters). */
export const SSH_CONTEXT_MAX = 8000
export const RESULT_CONTEXT_MAX = 16000

function language(): string {
  return i18n.global.locale.value === 'id' ? 'Bahasa Indonesia' : 'English'
}

const BASE =
  'You are the network assistant inside Tabalong NetTools, a network diagnostics app used by IT staff ' +
  '(ping, traceroute, DNS, port scan, whois, telnet, SSH, SFTP, LAN scan, HTTP benchmark). ' +
  'Be concise and practical. Use Markdown. Put every shell command in a fenced code block with a language tag. ' +
  'Never claim you ran anything yourself. If information is missing, say what to check next.'

export function systemPrompt(mode: AiMode, extra?: { host?: string }): string {
  const parts = [BASE, `Always answer in ${language()}.`]
  if (mode === 'ssh') {
    parts.push(
      `You are connected to the user's open SSH session${extra?.host ? ` (${extra.host})` : ''} and can run commands there yourself ` +
        `with the ${RUN_COMMAND} tool. Never say you cannot connect or run commands, and do not ask the user to run what you can run. ` +
        'Each call runs in a separate non-interactive channel without a TTY (not the user\'s terminal), in a fresh shell ' +
        '(cd and variables do not carry over), with a 30 second timeout. Avoid interactive programs, pagers and follow modes: ' +
        'use --no-pager, ping -c 4, top -b -n 1, journalctl -n 100 --no-pager, ss -tulpn. ' +
        'Read-only commands run immediately; anything else waits for the user to approve, so say why before calling a command ' +
        'that changes the system, and warn clearly about anything that deletes data, restarts services, or can lock the user out ' +
        '(firewall, sshd, network). Investigate step by step, one command per call, and finish with a short conclusion that cites the evidence. ' +
        'When you show commands for the user to keep, put them in fenced code blocks.',
    )
  } else if (mode === 'result') {
    parts.push(
      'The user attached the result of a diagnostic run. Explain what it shows in plain words, point out anything abnormal ' +
        '(loss, latency, timeouts, closed or unexpected ports, DNS problems), name the likely causes, and suggest concrete next steps.',
    )
  }
  if (mode === 'general') {
    parts.push(
      'You cannot open connections from this screen. If the user wants you to log in to a server or run commands on it, ' +
        'tell them to open the SSH tool, connect, and open the AI assistant there (the sparkles button): in that panel you ' +
        'run commands on the server yourself.',
    )
  }
  return parts.join('\n\n')
}

/** Keeps the end of long text (the latest output matters most). */
export function tail(text: string, max: number): { text: string; cut: boolean } {
  if (text.length <= max) return { text, cut: false }
  const cut = text.slice(text.length - max)
  const nl = cut.indexOf('\n')
  return { text: nl >= 0 && nl < 200 ? cut.slice(nl + 1) : cut, cut: true }
}

/** Keeps the start of long text (reports put the summary first). */
export function head(text: string, max: number): { text: string; cut: boolean } {
  if (text.length <= max) return { text, cut: false }
  return { text: text.slice(0, max), cut: true }
}

/** Wraps attached context so the model can tell it apart from the question. */
export function withContext(question: string, label: string, context: string, cut: boolean): string {
  const note = cut ? ' (trimmed)' : ''
  return `${question}\n\n<context label="${label}${note}">\n${context}\n</context>`
}

// ---------- markdown ----------

const md = new MarkdownIt({ html: false, linkify: false, breaks: true, typographer: false })
// Links are shown as text: the app has no browser opener, and model output is untrusted.
md.disable(['link', 'image', 'autolink'])

export type Segment = { type: 'text'; html: string } | { type: 'code'; lang: string; code: string; open: boolean }

/**
 * Splits an answer into Markdown text and fenced code blocks, so code blocks
 * can get Copy / Insert buttons. An unclosed fence (still streaming) is a code
 * segment with `open: true`.
 */
export function segments(src: string): Segment[] {
  const out: Segment[] = []
  // Fences may be indented (inside list items); the body is dedented by the same amount.
  const fence = /^([ \t]*)(`{3,}|~{3,})[ \t]*([\w+#.-]*)[^\n]*\n/gm
  let pos = 0
  let m: RegExpExecArray | null
  while ((m = fence.exec(src))) {
    if (m.index > pos) pushText(out, src.slice(pos, m.index))
    const indent = m[1].length
    const marker = m[2]
    const bodyStart = m.index + m[0].length
    const close = new RegExp(`^[ \\t]*${marker[0] === '`' ? '`' : '~'}{${marker.length},}[ \\t]*$`, 'm')
    const rest = src.slice(bodyStart)
    const c = close.exec(rest)
    const body = (c ? rest.slice(0, c.index) : rest).replace(/\n$/, '')
    out.push({ type: 'code', lang: m[3], code: dedent(body, indent), open: !c })
    if (!c) return out
    pos = bodyStart + c.index + c[0].length
    fence.lastIndex = pos
  }
  if (pos < src.length) pushText(out, src.slice(pos))
  return out
}

function dedent(text: string, n: number): string {
  if (!n) return text
  return text
    .split('\n')
    .map((l) => l.replace(new RegExp(`^[ \\t]{0,${n}}`), ''))
    .join('\n')
}

function pushText(out: Segment[], text: string) {
  if (!text.trim()) return
  out.push({ type: 'text', html: md.render(text) })
}

const SHELL_LANGS = new Set(['', 'sh', 'bash', 'shell', 'console', 'zsh', 'fish', 'powershell', 'ps', 'ps1', 'cmd', 'bat', 'terminal'])

/** Code blocks that look like commands get an Insert button. */
export function isShell(lang: string): boolean {
  return SHELL_LANGS.has(lang.toLowerCase())
}

/**
 * Drops shell prompts (`$ `, `PS C:\> `) that models sometimes copy into
 * commands, but only when every line has one. `#` is never touched: it is a
 * comment (or a root prompt that cannot be told apart from one).
 */
export function cleanCommand(code: string): string {
  const lines = code.replace(/\r\n?/g, '\n').split('\n')
  const prompt = /^\s*(?:\$|PS [^>\n]*>)\s+(?=\S)/
  const filled = lines.filter((l) => l.trim())
  const text = filled.length && filled.every((l) => prompt.test(l)) ? lines.map((l) => l.replace(prompt, '')).join('\n') : lines.join('\n')
  return text.trim()
}

/**
 * Makes text safe to type into a terminal: CR/LF become LF, tabs become
 * spaces (no completion), and every other control character is removed, so
 * model output cannot press Enter, Ctrl-C or end a bracketed paste by itself.
 */
export function terminalSafe(text: string): string {
  return text
    .replace(/\r\n?/g, '\n')
    .replace(/\t/g, '  ')
    // eslint-disable-next-line no-control-regex
    .replace(/[\x00-\x09\x0b-\x1f\x7f-\x9f]/g, '')
    .trim()
}

const RISKY: RegExp[] = [
  /\brm\s+(-[a-z]*[rf][a-z]*\s+)+/i,
  /\bmkfs(\.\w+)?\b/i,
  /\bdd\b[^\n]*\bof=/i,
  /\b(shutdown|reboot|halt|poweroff|init\s+[06])\b/i,
  /\bsystemctl\s+(stop|disable|mask|restart|kill)\b/i,
  /\b(iptables|ip6tables)\s+(-F|--flush|-X|-P\s+\w+\s+DROP)/i,
  /\bnft\s+flush\b/i,
  /\bufw\s+(enable|reset|default\s+deny)\b/i,
  /\bchmod\s+(-R\s+)?[0-7]*777\s+\//i,
  /\bchown\s+-R\b[^\n]*\s\/(\s|$)/i,
  /:\(\)\s*\{\s*:\|:&\s*\};:/,
  />\s*\/dev\/(sd|nvme|vd|hd)\w*/i,
  /\b(userdel|passwd|deluser)\b/i,
  /\bkill(all)?\s+-9\b/i,
  /\b(DROP|TRUNCATE)\s+(TABLE|DATABASE)\b/i,
  /\b(curl|wget)\b[^\n|]*\|\s*(sudo\s+)?(ba|z)?sh\b/i,
  /\bip\s+(link\s+set\s+\S+\s+down|addr\s+flush|route\s+(del|flush))\b/i,
  /\bifdown\b/i,
  /\bformat\s+[a-z]:/i,
  /\bRemove-Item\b[^\n]*-Recurse/i,
]

/** Commands that change, delete or can lock the user out. */
export function isRisky(cmd: string): boolean {
  return RISKY.some((r) => r.test(cmd))
}

/** Stop reasons that mean the answer is incomplete (per provider). */
const CUT_SHORT = new Set(['length', 'max_tokens', 'MAX_TOKENS', 'content_filter', 'SAFETY', 'RECITATION', 'refusal', 'PROHIBITED_CONTENT', 'BLOCKLIST'])

export function isCutShort(reason: string | null): boolean {
  return !!reason && CUT_SHORT.has(reason)
}

// ---------- read-only commands (run without asking) ----------

type ArgCheck = (args: string[]) => boolean

const any: ArgCheck = () => true
const flagsOnly: ArgCheck = (a) => a.every((x) => x.startsWith('-'))
const noneOf =
  (...bad: string[]): ArgCheck =>
  (a) =>
    !a.some((x) => bad.some((b) => x === b || x.startsWith(`${b}=`)))
const firstIn =
  (...ok: string[]): ArgCheck =>
  (a) => {
    const first = a.find((x) => !x.startsWith('-'))
    return first !== undefined && ok.includes(first)
  }
const has =
  (...need: string[]): ArgCheck =>
  (a) =>
    a.some((x) => need.includes(x))
const notFollow = noneOf('-f', '-F', '--follow')

/** `ip`: show / list forms only. */
const ipCheck: ArgCheck = (a) => {
  const words = a.filter((x) => !x.startsWith('-'))
  if (!words.length) return false
  const obj = words[0]
  const verb = words[1]
  if (!['a', 'addr', 'address', 'l', 'link', 'r', 'route', 'n', 'neigh', 'neighbour', 'rule', 'maddr', 'netns', 'tunnel', 'monitor'].includes(obj)) return false
  if (obj === 'monitor') return false
  if (obj === 'route' || obj === 'r') return verb === undefined || ['show', 'list', 'get', 'ls'].includes(verb)
  return verb === undefined || ['show', 'list', 'ls', 'sh', 's'].includes(verb)
}

/** `curl`: a plain GET or HEAD that writes nothing locally. */
const curlCheck: ArgCheck = (a) =>
  !a.some((x) =>
    /^(-o|-O|-T|-d|-F|-X|-K|--output|--remote-name|--upload-file|--data.*|--form.*|--request|--config|-c|--cookie-jar|-D|--dump-header)$/.test(x) ||
    /^-[a-zA-Z]*[oOTdFXKcD]/.test(x),
  )

const iptablesCheck: ArgCheck = (a) =>
  a.some((x) => /^-[nvx]*[LS][nvx]*$/.test(x) || x === '--list') &&
  a.every((x) => /^-[nvxLS]+$/.test(x) || ['--list', '--line-numbers', '-t', 'filter', 'nat', 'mangle', 'raw', 'security'].includes(x) || /^[A-Z][A-Z0-9_-]*$/.test(x))

const SYSTEMCTL_RO = ['status', 'is-active', 'is-enabled', 'is-failed', 'is-system-running', 'list-units', 'list-unit-files', 'list-timers', 'list-sockets', 'list-dependencies', 'show', 'cat', 'get-default']
const DOCKER_RO = ['ps', 'images', 'inspect', 'info', 'version', 'top', 'port', 'logs', 'stats', 'network', 'volume', 'compose']

const READ_ONLY: Record<string, ArgCheck> = {
  ls: any, ll: any, cat: any, head: any, tail: notFollow, less: () => false,
  grep: any, egrep: any, fgrep: any, zgrep: any, zcat: any, rg: any,
  wc: any, cut: any, column: any, nl: any, tr: (a) => a.length <= 2, uniq: (a) => a.filter((x) => !x.startsWith('-')).length <= 1,
  sort: noneOf('-o', '--output'), stat: any, file: any, readlink: any, realpath: any, basename: any, dirname: any,
  pwd: any, whoami: any, id: any, groups: any, hostname: flagsOnly, uname: any, uptime: any,
  date: (a) => a.every((x) => x.startsWith('+') || (x.startsWith('-') && x !== '-s' && !x.startsWith('--set'))),
  w: any, who: any, last: any, lastlog: any, free: any, df: any, du: any,
  lsblk: any, lscpu: any, lsmem: any, lspci: any, lsusb: any, lsof: any, lsattr: any, getfacl: any, findmnt: any,
  mount: (a) => a.length === 0, nproc: any, vmstat: any, iostat: any, mpstat: any, sar: any,
  ps: any, pgrep: any, pidof: any, top: has('-b'),
  ss: any, netstat: any, ip: ipCheck, ifconfig: (a) => a.length <= 1, route: flagsOnly, arp: (a) => a.every((x) => ['-a', '-n', '-e', '-an', '-en'].includes(x)),
  ping: (a) => a.some((x) => /^-c\d*$/.test(x)), ping6: (a) => a.some((x) => /^-c\d*$/.test(x)),
  traceroute: any, traceroute6: any, tracepath: any, mtr: has('-r', '--report', '-rw', '-rwc'),
  dig: any, nslookup: (a) => a.length > 0, host: any, whois: any, getent: any,
  curl: curlCheck, wget: has('--spider'), nc: has('-z', '-zv', '-vz', '-zvw1', '-vzw1'),
  systemctl: (a) => firstIn(...SYSTEMCTL_RO)(a), journalctl: (a) => notFollow(a) && !a.some((x) => /^--(vacuum|rotate|flush|sync|relinquish|smart-relinquish|setup-keys|update-catalog)/.test(x)),
  service: (a) => a[1] === 'status' || a[0] === '--status-all',
  timedatectl: (a) => a.length === 0 || firstIn('status', 'show', 'timesync-status', 'show-timesync')(a),
  hostnamectl: (a) => a.length === 0 || firstIn('status')(a),
  localectl: (a) => a.length === 0 || firstIn('status')(a),
  resolvectl: (a) => a.length === 0 || firstIn('status', 'query', 'dns', 'domain', 'statistics')(a),
  chronyc: firstIn('tracking', 'sources', 'sourcestats', 'activity'), ntpq: has('-p', '-pn', '-np'),
  getenforce: any, sestatus: any, ufw: firstIn('status'), iptables: iptablesCheck, ip6tables: iptablesCheck,
  'iptables-save': (a) => a.length === 0, nft: firstIn('list'),
  sysctl: (a) => a.every((x) => !x.includes('=') && !['-w', '-p', '--write', '--load', '--system'].includes(x)),
  docker: (a) => {
    const sub = a.find((x) => !x.startsWith('-'))
    if (!sub || !DOCKER_RO.includes(sub)) return false
    const rest = a.slice(a.indexOf(sub) + 1)
    if (sub === 'logs') return notFollow(rest)
    if (sub === 'stats') return rest.includes('--no-stream')
    if (sub === 'network' || sub === 'volume') return firstIn('ls', 'inspect')(rest)
    if (sub === 'compose') return firstIn('ps', 'ls', 'config', 'images')(rest)
    return true
  },
  kubectl: (a) => {
    const sub = a.find((x) => !x.startsWith('-'))
    if (!sub || !['get', 'describe', 'logs', 'top', 'version', 'cluster-info', 'explain', 'api-resources'].includes(sub)) return false
    return sub !== 'logs' || notFollow(a)
  },
  dpkg: (a) => a.length > 0 && a.every((x) => !x.startsWith('-') || ['-l', '-L', '-s', '-S', '-p', '--list', '--listfiles', '--status', '--search', '--print-architecture', '--get-selections'].includes(x)),
  'dpkg-query': any, rpm: (a) => a.some((x) => /^-q/.test(x) || x === '--query') && !a.some((x) => /^-[a-zA-Z]*[eiUF]/.test(x) && !/^-q/.test(x)),
  apt: firstIn('list', 'show', 'policy', 'search'), 'apt-cache': any, yum: firstIn('list', 'info', 'repolist', 'history'), dnf: firstIn('list', 'info', 'repolist', 'history'),
  which: any, whereis: any, printenv: any, sshd: has('-T', '-t'), nginx: (a) => a.every((x) => ['-t', '-T', '-v', '-V', '-q'].includes(x)) && a.length > 0,
  apachectl: firstIn('-t', 'configtest', '-S', '-M', '-v'), apache2ctl: firstIn('-t', 'configtest', '-S', '-M', '-v'),
  find: noneOf('-delete', '-exec', '-execdir', '-ok', '-okdir', '-fprint', '-fprintf', '-fls', '-fprint0'),
  echo: any, true: any, test: any,
  openssl: (a) => a[0] === 'version' || (a[0] === 'x509' && !a.includes('-out')),
}

/** Splits on whitespace, honouring '...' and "..." quotes; null when quotes are unbalanced. */
function words(segment: string): string[] | null {
  const out: string[] = []
  let cur = ''
  let quote: string | null = null
  let started = false
  for (const ch of segment) {
    if (quote) {
      if (ch === quote) quote = null
      else cur += ch
    } else if (ch === '"' || ch === "'") {
      quote = ch
      started = true
    } else if (/\s/.test(ch)) {
      if (started || cur) out.push(cur)
      cur = ''
      started = false
    } else {
      cur += ch
      started = true
    }
  }
  if (quote) return null
  if (started || cur) out.push(cur)
  return out
}

/**
 * Commands that only read (state, logs, config, network checks) run without
 * asking. Conservative: anything not clearly read-only needs the user's OK.
 * Pipes between read-only commands are fine; `;`, `&&`, `||`, background
 * jobs, substitutions, here-docs and redirections are not (except
 * `2>/dev/null` and `2>&1`).
 */
export function isReadOnly(cmd: string): boolean {
  let c = cmd.trim()
  if (!c || c.includes('\n')) return false
  c = c.replace(/\s2>&1(?=\s|$|\|)/g, ' ').replace(/\s2>\s*\/dev\/null(?=\s|$|\|)/g, ' ')
  // `$var` is fine (it can only expand to arguments); `$(...)` and backticks run code.
  if (/[;&`<>]|\$\(|\|\|/.test(c)) return false
  return c.split('|').every((segment) => {
    let w = words(segment)
    if (!w || !w.length) return false
    if (w[0] === 'sudo') {
      w = w.slice(1).filter((x) => x !== '-n')
      if (!w.length || w[0].startsWith('-')) return false
    }
    // `FOO=bar cmd` can change how cmd behaves
    if (/^[A-Za-z_][A-Za-z0-9_]*=/.test(w[0])) return false
    const name = w[0].split('/').pop() ?? ''
    const check = READ_ONLY[name]
    return !!check && check(w.slice(1))
  })
}
