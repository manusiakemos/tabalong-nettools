/**
 * Prompts and text helpers for the BYOK AI assistant: markdown segments with
 * code blocks, risky shell command detection, and context trimming.
 */
import MarkdownIt from 'markdown-it'
import { i18n } from '@/i18n'
import { stripAnsi } from './format'
import type { AiToolCall, AiToolSpec, ExecOutput, ExpectedLogin } from './ipc'
import type { TermRunState } from './termAgent'

/** ssh: an open SSH session; result: a tool result; devops: the AI screen, with the server list */
export type AiMode = 'ssh' | 'result' | 'devops'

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
  /**
   * queued: the answer is still streaming; waiting: the terminal is busy (a
   * program runs or text is typed); pending: waiting for the user's approval;
   * input: the command asks the user something in the terminal (sudo password)
   */
  status: 'queued' | 'waiting' | 'pending' | 'running' | 'input' | 'done' | 'denied' | 'cancelled' | 'error'
  output?: ExecOutput & { note?: string; left?: boolean }
  error?: string
  /** shown on the approval card (e.g. the terminal prompt was not recognised) */
  warning?: string
  /** agent tools (DevOps): what the call does; such runs get their own card */
  title?: string
  /** agent tools: details shown on the card (server fields, changes) */
  fields?: { label: string; value: string }[]
  /** agent tools: one entry per server a command runs on */
  targets?: AiTargetRun[]
  /** agent tools: the approval is destructive (delete, risky command) */
  danger?: boolean
  /** agent tools: label of the approve button */
  approveLabel?: string
  /** agent tools: what the model receives, set by the agent */
  result?: string
}

/** One server of a command run on several servers. */
export interface AiTargetRun {
  serverId: string
  name: string
  host: string
  /** `user@host:port` it logs in as (shown on the card) */
  login?: string
  /** the login as approved; the backend refuses a server that changed since */
  expected?: ExpectedLogin
  /** skipped: cannot run there (no saved SSH credential) */
  status: 'queued' | 'running' | 'done' | 'error' | 'cancelled' | 'skipped'
  output?: ExecOutput
  error?: string
}

/** What an agent gets from the chat while it runs a call. */
export interface AiAgentIo {
  /** shows the approval buttons and waits for the user; false = denied or stopped */
  approve: () => Promise<boolean>
  /** Stop was pressed */
  aborted: () => boolean
  /** the card changed (keeps the chat scrolled down) */
  changed: () => void
}

/**
 * Tools beyond `run_command`, run by the screen that owns the chat (the
 * DevOps assistant). Every call gets a card and a result for the model.
 */
export interface AiAgent {
  specs: () => AiToolSpec[]
  /** builds the card for a call, while the answer still streams */
  describe: (call: AiToolCall) => AiToolRun
  /** runs a call (asking `io.approve()` when needed) and sets `run.result` */
  execute: (run: AiToolRun, io: AiAgentIo) => Promise<void>
  /** Stop: cancels whatever runs now */
  cancel: () => void
  /** extra system prompt text (e.g. the saved groups) */
  context?: () => string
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

/**
 * Runs commands for the model on the open SSH session: typed into the
 * user's terminal (`terminal`), or on a separate exec channel (`exec`).
 */
export interface AiCommandRunner {
  kind: 'terminal' | 'exec'
  run: (
    command: string,
    execId: string,
    opts?: { auto?: boolean; onState?: (s: TermRunState) => void },
  ) => Promise<ExecOutput & { note?: string; left?: boolean }>
  cancel: (execId: string) => void
  /** waits until the runner can take a command (terminal at its prompt) */
  prepare?: (execId: string, onState?: (s: TermRunState) => void) => Promise<void>
  /** whether read-only commands may run without asking right now */
  autoAllowed?: () => boolean
  /** a caution for the approval card, after prepare() */
  warning?: () => string | null
}

export const RUN_COMMAND = 'run_command'

const RUN_COMMAND_PARAMS = {
  type: 'object',
  properties: {
    command: { type: 'string', description: 'The shell command to run.' },
    reason: { type: 'string', description: 'One short sentence: why this command is needed.' },
  },
  required: ['command'],
}

export function runCommandTool(kind: AiCommandRunner['kind']): AiToolSpec {
  return {
    name: RUN_COMMAND,
    description:
      kind === 'terminal'
        ? "Type one shell command line into the user's open SSH terminal (the user watches it run) and get what it printed and, " +
          'in bash/zsh, its exit code. Same interactive shell for every call: cd, environment and sudo -i carry over. ' +
          "Read-only commands run immediately; anything else waits for the user's approval."
        : 'Run a shell command on the connected server over SSH and get its exit code, stdout and stderr. ' +
          'Runs without a TTY in a fresh non-interactive shell, with a 30 second timeout. ' +
          "Read-only commands run immediately; anything else waits for the user's approval.",
    parameters: RUN_COMMAND_PARAMS,
  }
}

/** Upper bound for each output stream sent back to the model (characters, the end is kept). */
export const TOOL_OUTPUT_MAX = 6000

/** What the model receives for a command it asked to run. */
export function toolResultText(run: AiToolRun): string {
  if (run.status === 'denied') return 'The user declined to run this command. Ask or suggest an alternative.'
  if (run.result !== undefined) return run.result
  if (run.status === 'cancelled') return 'Cancelled by the user before it finished.'
  if (run.status === 'error' || !run.output) return `Could not run the command: ${run.error ?? 'unknown error'}`
  const o = run.output
  const lines: string[] = []
  if (o.exitCode !== null && !o.timedOut && !o.cancelled) lines.push(`exit_code: ${o.exitCode}`)
  if (o.note) lines.push(`note: ${o.note}`)
  else if (o.timedOut)
    lines.push('status: stopped waiting after 30 s; the command may still be running on the server. Use a bounded variant (e.g. -c, -n, --no-pager)')
  else if (o.cancelled) lines.push('status: cancelled by the user; the command may still be running on the server')
  else if (o.exitCode === null && o.signal) lines.push(`signal: ${o.signal}`)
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
  'Never claim you ran anything you did not run. If information is missing, say what to check next.'

export function systemPrompt(mode: AiMode, extra?: { host?: string; runner?: AiCommandRunner['kind']; agent?: string }): string {
  const parts = [BASE, `Always answer in ${language()}.`]
  if (mode === 'ssh' && extra?.runner === 'terminal') {
    parts.push(
      `You are connected to the user's open SSH session${extra.host ? ` (${extra.host})` : ''} and run commands there yourself ` +
        `with the ${RUN_COMMAND} tool: each command is typed into the user's own terminal, so they watch it run. ` +
        'Never say you cannot connect or run commands, and do not ask the user to run what you can run. ' +
        'It is the same interactive shell every time (a real TTY): cd, environment, su and sudo -i carry over, so mind where you are. ' +
        'Send exactly one line per call (join steps with && or ;). Pagers and full-screen programs block the terminal: always use ' +
        '--no-pager or | cat (systemctl, journalctl, git, dpkg -l), ping -c 4, top -b -n 1, and never open editors, less, watch or follow modes. ' +
        'A read-only command still running after 30 s is stopped with q and Ctrl-C; an approved command still running after 120 s ' +
        'is left running in the terminal (you get the output so far) and the next command waits for the prompt. ' +
        'Never use ! anywhere in a command or start it with ^ (history expansion): such commands are refused; use find -not, grep -v, test ... || ... instead. ' +
        'If sudo asks for a password, the user types it in the terminal; prefer sudo -n when a password may not be wanted. ' +
        'Read-only commands run immediately; anything else waits for the user to approve, so say why before calling a command ' +
        'that changes the system, and warn clearly about anything that deletes data, restarts services, or can lock the user out ' +
        '(firewall, sshd, network). Investigate step by step, one command per call, and finish with a short conclusion that cites the evidence. ' +
        'When you show commands for the user to keep, put them in fenced code blocks.',
    )
  } else if (mode === 'ssh') {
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
  if (mode === 'devops') {
    parts.push(
      "You are also the user's DevOps assistant for the servers saved in My Server List in this app. Use the tools: " +
        'list_servers to see the servers (call it before acting on servers unless you just did), add_server, update_server and ' +
        'remove_server to manage the list (the user approves every change), and run_on_servers to run one shell command over SSH ' +
        'on one or many servers at once, chosen by group, tag or names. Never say you cannot reach the servers: use the tools. ' +
        "Each run logs in with the server's saved SSH user and credential, runs the command in a fresh non-interactive shell " +
        'without a TTY, and disconnects, so cd and variables do not carry over, and nothing may wait for input: use ' +
        'DEBIAN_FRONTEND=noninteractive apt-get -y, --no-pager, ping -c 4, top -b -n 1, journalctl -n 100 --no-pager. ' +
        'When the login user is not root, use sudo -n: a sudo password cannot be typed here; if sudo needs one, tell the user. ' +
        'Debian, Ubuntu and Proxmox package updates: to check, run apt list --upgradable 2>/dev/null (read-only, uses the package ' +
        'lists from the last update); to refresh the lists, apt-get update; to install, DEBIAN_FRONTEND=noninteractive apt-get -y ' +
        '-o Dpkg::Options::=--force-confdef -o Dpkg::Options::=--force-confold upgrade (stdin is closed, so a config file prompt ' +
        'would fail), but on Proxmox VE hosts always dist-upgrade instead of plain upgrade. Mention when a reboot is needed ' +
        '(/var/run/reboot-required, or a newer kernel installed than the running one), and never reboot without being asked. ' +
        'Read-only commands run immediately; anything else waits for the user to approve the whole batch, so first say what will ' +
        'change and on which servers. Warn clearly about reboots, service restarts, deletions, and firewall, sshd or network changes. ' +
        'Check before you change, and for a risky change try one server before the rest. A command still running at its timeout ' +
        '(30 s read-only, 30 min approved by default) is killed, which can leave dpkg half done: give package upgrades timeoutSec 3600, ' +
        'and if one was cut off, check dpkg --audit and repair with dpkg --configure -a. ' +
        'After a run, summarise per server (a short table: server, result) and cite the evidence. ' +
        'Passwords and private keys are never shown to you and you cannot create them: the user saves SSH credentials in the SSH ' +
        'tool, and you assign one to a server by its label. A server without a saved credential cannot be reached until the user ' +
        'assigns one. The port of a server with an SSH login is its SSH port (empty = 22). Unknown host keys are confirmed by the user.',
    )
    if (extra?.agent) parts.push(extra.agent)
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

/**
 * Invisible or reordering characters (zero-width, bidi overrides, line
 * separators, C0/C1 controls other than tab and newline): the command shown
 * on an approval card could read differently from the one that runs.
 */
// eslint-disable-next-line no-control-regex
const HIDDEN = /[\p{Cf}\u2028\u2029\x00-\x08\x0b-\x1f\x7f-\x9f]/u

export function hasHiddenChars(cmd: string): boolean {
  return HIDDEN.test(cmd)
}

export const HIDDEN_CHARS_ERROR =
  'the command contains invisible or control characters (zero-width, bidi, carriage return); send it as plain text'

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
//
// Only commands that cannot change the host, run other programs, or send data
// anywhere run without the user's approval. Anything that opens a network
// connection (ping, curl, dig, ...) needs approval too: remote output could
// steer the model into sending what it has seen to another host.

interface Token {
  v: string
  /** has an unquoted glob, brace, `$` or `~` (or `$` in double quotes): the shell may expand it */
  expands: boolean
}

/** Splits on whitespace honouring '...' and "..."; null when quotes are unbalanced. */
function tokens(segment: string): Token[] | null {
  const out: Token[] = []
  let cur = ''
  let expands = false
  let started = false
  let quote: '"' | "'" | null = null
  for (const ch of segment) {
    if (quote) {
      if (ch === quote) quote = null
      else {
        if (quote === '"' && ch === '$') expands = true
        cur += ch
      }
    } else if (ch === '"' || ch === "'") {
      quote = ch
      started = true
    } else if (/\s/.test(ch)) {
      if (started) out.push({ v: cur, expands })
      cur = ''
      expands = false
      started = false
    } else {
      if ('*?[]{}$~'.includes(ch)) expands = true
      cur += ch
      started = true
    }
  }
  if (quote) return null
  if (started) out.push({ v: cur, expands })
  return out
}

type Check = (a: string[]) => boolean

/** Reads only, whatever the flags: arguments may use globs and variables. */
const PURE = new Set([
  'ls', 'cat', 'head', 'tail', 'wc', 'stat', 'readlink', 'realpath', 'basename', 'dirname', 'du', 'df', 'pwd',
  'whoami', 'id', 'groups', 'uname', 'uptime', 'w', 'who', 'free', 'nproc', 'lscpu', 'lsmem', 'lspci', 'lsusb',
  'lsblk', 'lsof', 'findmnt', 'getfacl', 'lsattr', 'ps', 'pgrep', 'pidof', 'cut', 'column', 'nl', 'tr', 'printenv',
  'which', 'whereis', 'grep', 'egrep', 'fgrep', 'zcat', 'echo', 'true', 'last', 'lastlog', 'vmstat',
  'iostat', 'mpstat', 'getenforce', 'sestatus', 'netstat',
])

const onlyFrom =
  (...ok: string[]): Check =>
  (a) =>
    a.every((x) => ok.includes(x))
const positionals = (a: string[]) => a.filter((x) => !x.startsWith('-'))
/** First word that is not a flag or the value of one of `valueFlags`. */
function firstWord(a: string[], valueFlags: string[] = []): string | undefined {
  for (let i = 0; i < a.length; i++) {
    if (valueFlags.includes(a[i])) i++
    else if (!a[i].startsWith('-')) return a[i]
  }
  return undefined
}
const flagsFrom = (a: string[], ok: string[]) => a.filter((x) => x.startsWith('-')).every((x) => ok.includes(x))

const SYSTEMCTL_RO = ['status', 'is-active', 'is-enabled', 'is-failed', 'is-system-running', 'list-units', 'list-unit-files', 'list-timers', 'list-sockets', 'list-dependencies', 'show', 'cat', 'get-default']
const SYSTEMCTL_VALUE_FLAGS = ['-t', '--type', '--state', '-p', '--property', '-n', '--lines', '-o', '--output']
const IP_OBJECTS = ['a', 'addr', 'address', 'l', 'link', 'r', 'route', 'n', 'neigh', 'neighbour', 'rule', 'maddr', 'netns', 'tunnel']
const IP_FLAGS = ['-4', '-6', '-s', '-d', '-br', '-brief', '-c', '-color', '-j', '-json', '-p', '-pretty', '-o', '-oneline', '-r', '-resolve', '-details', '-stats', '-statistics', '-h', '-human']
const PKG_FLAGS = ['-q', '-a', '-n', '-i', '-C', '--installed', '--upgradable', '--all-versions', '--names-only', '--full', '--cacheonly', '--available', '--all', '--upgrades']
const RPM_FLAGS = ['-q', '-qa', '-qi', '-ql', '-qf', '-qc', '-qd', '-qR', '-qip', '-qlp', '--query', '--all', '-a', '-i', '-l', '-f', '-c', '-d', '-R', '--info', '--list', '--file', '--configfiles', '--requires']

const CHECKED: Record<string, Check> = {
  sort: (a) => !a.some((x) => /^-[a-zA-Z]*o/.test(x) || x.startsWith('--output') || x.startsWith('--compress-program')),
  uniq: (a) => positionals(a).length <= 1,
  file: (a) => !a.some((x) => /^-[a-zA-Z]*C/.test(x) || x.startsWith('--compile')),
  hostname: onlyFrom('-f', '-s', '-i', '-I', '-d', '-a', '-A', '--fqdn', '--long', '--short', '--domain', '--ip-address', '--all-ip-addresses', '--all-fqdns'),
  date: (a) =>
    a.every((x) => x.startsWith('+') || ['-u', '-R', '--utc', '--universal', '--rfc-2822', '--rfc-email'].includes(x) || /^-I[a-z]*$/.test(x) || /^--iso-8601(=[a-z]+)?$/.test(x) || /^--rfc-3339=[a-z]+$/.test(x)),
  top: (a) => a.includes('-b') && a.every((x) => /^(-[bcHi]+|-[nd]|-[nd][\d.]+|[\d.]+)$/.test(x)),
  ss: (a) => !a.some((x) => /^-[a-zA-Z]*[KD]/.test(x) || x.startsWith('--kill') || x.startsWith('--diag')),
  ip: (a) => {
    let i = 0
    while (i < a.length && a[i].startsWith('-')) {
      if (!IP_FLAGS.includes(a[i])) return false
      i++
    }
    const obj = a[i]
    const verb = a[i + 1]
    if (!obj || !IP_OBJECTS.includes(obj)) return false
    if (a.slice(i + 1).some((x) => x.startsWith('-') && !IP_FLAGS.includes(x))) return false
    const verbs = obj === 'r' || obj === 'route' ? ['show', 'list', 'ls', 'get'] : ['show', 'list', 'ls', 'sh', 's']
    return verb === undefined || verbs.includes(verb)
  },
  ifconfig: (a) => a.length === 0 || (a.length === 1 && (a[0] === '-a' || (/^[a-z][\w.:-]*$/.test(a[0]) && !['up', 'down'].includes(a[0])))),
  route: onlyFrom('-n', '-e', '-ee', '-v', '-4', '-6'),
  arp: onlyFrom('-a', '-n', '-e', '-an', '-en'),
  systemctl: (a) => {
    const w = firstWord(a, SYSTEMCTL_VALUE_FLAGS)
    return !!w && SYSTEMCTL_RO.includes(w) && !a.some((x) => ['-H', '--host', '-M', '--machine', '--root', '--image'].includes(x) || x.startsWith('--host=') || x.startsWith('--root='))
  },
  journalctl: (a) =>
    !a.some((x) => /^-[a-zA-Z]*f/.test(x) || /^--(follow|vacuum|rotate|flush|sync|relinquish|smart-relinquish|setup-keys|update-catalog|cursor-file|new-id128|list-catalog)/.test(x)),
  service: (a) => (a.length === 2 && a[1] === 'status' && /^[\w@.-]+$/.test(a[0])) || (a.length === 1 && a[0] === '--status-all'),
  timedatectl: (a) => a.length === 0 || (a.length === 1 && ['status', 'show', 'timesync-status', 'show-timesync'].includes(a[0])),
  hostnamectl: (a) => a.length === 0 || (a.length === 1 && a[0] === 'status'),
  localectl: (a) => a.length === 0 || (a.length === 1 && a[0] === 'status'),
  resolvectl: (a) => a.length === 0 || (['status', 'statistics'].includes(a[0]) && a.length <= 2),
  chronyc: (a) => a.length === 1 && ['tracking', 'sources', 'sourcestats', 'activity'].includes(a[0]),
  ntpq: onlyFrom('-p', '-n', '-pn', '-np'),
  ufw: (a) => a[0] === 'status' && a.length <= 2 && (a.length === 1 || ['verbose', 'numbered'].includes(a[1])),
  iptables: (a) => iptablesRo(a),
  ip6tables: (a) => iptablesRo(a),
  'iptables-save': onlyFrom('-c'),
  nft: (a) => a[0] === 'list' && !a.some((x) => x.startsWith('-')),
  sysctl: (a) => a.every((x) => /^-[anNebqA]+$/.test(x) || /^[a-z0-9_.\/-]+$/.test(x)),
  docker: (a) => {
    const [sub, ...rest] = a
    switch (sub) {
      case 'ps':
      case 'images':
      case 'inspect':
      case 'info':
      case 'version':
      case 'top':
      case 'port':
        return true
      case 'logs':
        return !rest.some((x) => /^-[a-zA-Z]*f/.test(x) || x === '--follow')
      case 'stats':
        return rest.includes('--no-stream')
      case 'network':
      case 'volume':
        return ['ls', 'inspect'].includes(rest[0])
      case 'compose':
        return ['ps', 'ls', 'images'].includes(rest[0])
      default:
        return false
    }
  },
  kubectl: (a) => {
    if (!['get', 'describe', 'logs', 'top', 'version', 'explain', 'api-resources', 'api-versions'].includes(a[0])) return false
    return a[0] !== 'logs' || !a.some((x) => /^-[a-zA-Z]*f/.test(x) || x === '--follow')
  },
  dpkg: (a) => ['-l', '-L', '-s', '-S', '-p', '--list', '--listfiles', '--status', '--search', '--print-architecture', '--get-selections'].includes(a[0]) && !a.slice(1).some((x) => x.startsWith('-')),
  'dpkg-query': (a) => ['-l', '-W', '-L', '-s', '-S', '--list', '--show', '--listfiles', '--status', '--search'].includes(a[0]) && !a.slice(1).some((x) => x.startsWith('-')),
  rpm: (a) => a.some((x) => x.startsWith('-q') || x === '--query') && flagsFrom(a, RPM_FLAGS),
  apt: (a) => ['list', 'show', 'policy', 'search'].includes(a[0]) && flagsFrom(a, PKG_FLAGS),
  'apt-cache': (a) => ['show', 'policy', 'search', 'depends', 'rdepends', 'showpkg', 'madison', 'pkgnames', 'stats'].includes(a[0]) && flagsFrom(a, PKG_FLAGS),
  yum: (a) => ['list', 'info', 'repolist'].includes(a[0]) && flagsFrom(a, PKG_FLAGS),
  dnf: (a) => ['list', 'info', 'repolist'].includes(a[0]) && flagsFrom(a, PKG_FLAGS),
  sshd: (a) => {
    if (!a.includes('-T') && !a.includes('-t')) return false
    for (let i = 0; i < a.length; i++) {
      if (a[i] === '-C' || a[i] === '-f') i++
      else if (a[i] !== '-T' && a[i] !== '-t') return false
    }
    return true
  },
  nginx: (a) => a.length > 0 && a.every((x) => ['-t', '-T', '-v', '-V', '-q'].includes(x)),
  apachectl: (a) => a.length === 1 && ['-t', 'configtest', '-S', '-M', '-v', '-V'].includes(a[0]),
  apache2ctl: (a) => a.length === 1 && ['-t', 'configtest', '-S', '-M', '-v', '-V'].includes(a[0]),
  find: (a) => !a.some((x) => ['-delete', '-exec', '-execdir', '-ok', '-okdir', '-fprint', '-fprintf', '-fprint0', '-fls'].includes(x)),
  getent: (a) => ['passwd', 'group', 'services', 'protocols'].includes(a[0]),
  openssl: (a) => a.length === 1 && a[0] === 'version',
  mount: (a) => a.length === 0,
}

function iptablesRo(a: string[]): boolean {
  return (
    a.some((x) => /^-[nvx]*[LS][nvx]*$/.test(x) || x === '--list') &&
    a.every((x) => /^-[nvxLS]+$/.test(x) || ['--list', '--line-numbers', '-t', 'filter', 'nat', 'mangle', 'raw', 'security'].includes(x) || /^[A-Z][A-Z0-9_-]*$/.test(x))
  )
}

/**
 * Whether a command may run without asking. Conservative: anything not
 * clearly read-only needs the user's OK. Pipes between read-only commands
 * are fine; `;`, `&&`, `||`, `&`, substitutions, here-docs, backslashes and
 * redirections are not (except `2>/dev/null` and `2>&1`). Commands are
 * looked up by plain name only, never by path (`/tmp/x/ls` is not `ls`).
 */
export function isReadOnly(cmd: string): boolean {
  let c = cmd.trim()
  if (!c || c.length > 2000) return false
  c = c.replace(/ 2>&1(?= |\||$)/g, ' ').replace(/ 2>\/dev\/null(?= |\||$)/g, ' ')
  // eslint-disable-next-line no-control-regex
  if (/[;&`<>\\\x00-\x1f\x7f]|\$\(|\|\|/.test(c)) return false
  return c.split('|').every((segment) => {
    let t = tokens(segment)
    if (!t?.length) return false
    if (t[0].v === 'sudo') {
      t = t.slice(1)
      if (t[0]?.v === '-n') t = t.slice(1)
    }
    const name = t[0]
    if (!name || name.expands || !/^[a-z][a-z0-9._+-]*$/.test(name.v)) return false
    const args = t.slice(1)
    if (PURE.has(name.v)) return true
    const check = CHECKED[name.v]
    // expanded words could turn into flags these checks never saw
    return !!check && !args.some((x) => x.expands) && check(args.map((x) => x.v))
  })
}
