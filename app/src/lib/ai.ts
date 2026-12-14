/**
 * Prompts and text helpers for the BYOK AI assistant: markdown segments with
 * code blocks, risky shell command detection, and context trimming.
 */
import MarkdownIt from 'markdown-it'
import { i18n } from '@/i18n'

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

/** One chat turn as kept in memory. */
export interface AiMsg {
  role: 'user' | 'assistant'
  /** what the model receives (question plus attached context) */
  content: string
  /** what the user sees */
  display: string
  /** labels of the attached context */
  attached: string[]
  error?: string
  /** shown under an answer that stopped early or came back empty */
  notice?: string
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
      `The user is in an interactive SSH session${extra?.host ? ` on ${extra.host}` : ''}. ` +
        'Commands you suggest are typed into that terminal only after the user presses Insert, and never run automatically. ' +
        'Prefer read-only commands. One command per code block unless steps must run together. ' +
        'Explain in one sentence what each command does, and warn clearly before anything that changes or deletes data, ' +
        'restarts services, or can lock the user out (firewall, sshd, network config).',
    )
  } else if (mode === 'result') {
    parts.push(
      'The user attached the result of a diagnostic run. Explain what it shows in plain words, point out anything abnormal ' +
        '(loss, latency, timeouts, closed or unexpected ports, DNS problems), name the likely causes, and suggest concrete next steps.',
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
