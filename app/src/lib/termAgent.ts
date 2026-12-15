/**
 * Runs AI commands in the user's own SSH terminal, the way a person would:
 * typed at the prompt, visible, in the same shell (cd, sudo -i and
 * environment carry over, sudo passwords are typed by the user).
 *
 * To know when a command ends and with which exit code, a one-line hook is
 * installed once in bash or zsh: it prints an invisible OSC 6973 marker
 * before every prompt. The hook line itself is hidden from the terminal and
 * replaced by a short notice. Other shells and device CLIs get the basic
 * mode: the end of a command is detected when its prompt comes back, and
 * there is no exit code.
 *
 * All output passes through `filter()` before it reaches xterm, which strips
 * the markers, hides the hook line and records what the AI command printed.
 */
import type { ExecOutput } from './ipc'

/** What the terminal shows around the cursor (from xterm's buffer). */
export interface TermSnapshot {
  /** a full-screen program (vim, top, tmux) has the alternate screen */
  alternate: boolean
  /** cursor line, from column 0 to the cursor */
  beforeCursor: string
  /** cursor line after the cursor, right-trimmed */
  afterCursor: string
  /** the shell asked for bracketed paste */
  bracketedPaste: boolean
}

export interface TermAgentDeps {
  /** types into the remote terminal */
  send: (data: string) => void
  snapshot: () => TermSnapshot | null
  /** dim notice line shown in place of the hidden hook line */
  hookNotice: (hooked: boolean) => string
}

export type TermRunState = 'waiting' | 'running' | 'input'

/**
 * Result of a terminal run. `note` tells the model what happened besides the
 * output; `left` = an approved command still runs in the terminal.
 */
export type TermOutput = ExecOutput & { note?: string; left?: boolean }

const MARK = '\x1b]6973;'
const MARK_BYTES = new TextEncoder().encode(MARK)

/**
 * The hook, typed once per shell (leading space: kept out of bash history
 * with the usual HISTCONTROL). Idempotent; keeps the user's own
 * PROMPT_COMMAND / precmd hooks. sh, dash and ash answer with `N` (no hook).
 *
 * Markers carry a random per-session nonce: a program on the server that
 * prints a look-alike marker cannot make the app think the prompt is back.
 * The nonce lives only in the shell's (unexported) function body. If the
 * user exported PROMPT_COMMAND, child shells do not know `__nt_pc`: the
 * `2>/dev/null` keeps them quiet.
 */
export function hookLine(nonce: string): string {
  const mark = `\\033]6973;${nonce};`
  // zsh/bash syntax goes through eval, so sh, dash and ash parse only strings
  const zsh =
    `__nt_pc(){ printf '${mark}D;%s\\007' "$?"; }; typeset -ga precmd_functions;` +
    ` (( \${precmd_functions[(I)__nt_pc]} )) || precmd_functions=(__nt_pc $precmd_functions)`
  const bash =
    `__nt_pc(){ local s=$?; printf '${mark}D;%s\\007' "$s"; return $s; };` +
    ` case ";\${PROMPT_COMMAND-};" in *";__nt_pc 2>/dev/null;"*) ;;` +
    ` *) PROMPT_COMMAND="__nt_pc 2>/dev/null\${PROMPT_COMMAND:+;$PROMPT_COMMAND}";; esac`
  return (
    ` if [ -n "\${ZSH_VERSION-}" ]; then eval ${shQuote(zsh)};` +
    ` elif [ -n "\${BASH_VERSION-}" ]; then eval ${shQuote(bash)};` +
    ` else printf '${mark}N\\007'; fi`
  )
}

/** Single-quotes a string for a POSIX shell. */
function shQuote(s: string): string {
  return `'${s.replace(/'/g, `'\\''`)}'`
}

function newNonce(): string {
  const b = new Uint8Array(8)
  crypto.getRandomValues(b)
  return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('')
}

/**
 * Interactive bash and zsh rewrite a line with `!` or a leading `^` through
 * history expansion before running it, so what runs can differ from what was
 * checked and shown. Such commands are never typed into the terminal. Any
 * `!` counts: quoting rules for history expansion differ between shells, and
 * guessing them wrong runs code without approval.
 */
export function usesHistoryExpansion(cmd: string): boolean {
  return cmd.includes('!') || /^\s*\^/.test(cmd)
}

/** A shell prompt that the hook can be typed into (bash/zsh/sh, starship/pure style). */
const SHELL_PROMPT = /[$#%❯»λ] $/
/** Any prompt-looking line end: shells, `mysql> `, RouterOS `] > `, Cisco `Router#`. */
const ANY_PROMPT = /(?:[$#%>❯»λ] |[\w)\]-][#>])$/
/** A full-screen pager left at its prompt (less -X, more, systemd's pager). */
const PAGER_LINE = /^(?::|\(END\)|--More--.*|lines \d+-\d+.*|.*\(press RETURN\))\s*$/
/** The command waits for a password or similar answer from the user. */
const ASKS_INPUT = /(password|passphrase|kata sandi|\[y\/n\]|\(yes\/no[^)]*\))[^\n]*[:?]\s*$/i
/** Keys that submit the current line. */
const SUBMIT = /[\r\n]/
/**
 * What xterm sends on its own (answers to cursor/device queries, focus and
 * mouse reports): not typing.
 */
const TERMINAL_REPLY = /^(?:\x1b\[[?>]?[\d;]*[cRn]|\x1b\[[IO]|\x1b\[<[\d;]+[Mm]|\x1b\[M[\s\S]{3}|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\))+$/

const OUTPUT_MAX = 64 * 1024
const HOOK_WAIT_MS = 3000
/** failed hook attempts per session (shells that do not answer print an error line each time) */
const HOOK_TRIES = 3
const POLL_MS = 120
/** how long to wait for the terminal before giving the model a reason */
const READY_WAIT_MS = 25_000
/** a quiet line that does not look like a prompt counts as "maybe ready" after this */
const UNSURE_QUIET_MS = 2500
const AUTO_TIMEOUT_MS = 30_000
const APPROVED_TIMEOUT_MS = 120_000
/** never wait for an answer to a password prompt longer than this */
const INPUT_MAX_MS = 10 * 60_000

const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms))

/** Turns captured terminal bytes into plain lines: OSC sequences go, CR overwrites. */
export function terminalText(raw: string): string {
  return raw
    .replace(/\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)/g, '')
    .split('\n')
    .map((l) => {
      const parts = l.replace(/\r+$/, '').split('\r')
      return parts[parts.length - 1]
    })
    .join('\n')
}

interface Running {
  id: string
  /** bytes the command printed, after the echo of the command line */
  out: string
  /** the shell echoed the command and the Enter: output starts after it */
  echoDone: boolean
  truncated: boolean
  exitCode: number | null
  done: boolean
}

/** prompt: a known prompt; unsure: quiet, but not a prompt we recognise */
type Ready = 'prompt' | 'unsure'

export class TerminalAgent {
  /** unknown: not tried in this shell yet; on: markers arrive; off: basic mode */
  hook: 'unknown' | 'on' | 'off' = 'unknown'
  private deps: TermAgentDeps
  private carry: Uint8Array = new Uint8Array(0)
  private decoder = new TextDecoder()
  private lastOutputAt = 0
  /** a marker came and no line was submitted since */
  private atPrompt = false
  /** the user typed on the current line (any key but Enter and friends) */
  private typed = false
  /** what the user typed since the last Enter (to spot history expansion) */
  private lineBuf = ''
  /** the last prepare() found an unrecognised prompt: commands need approval */
  private unsure = false
  /** prompt line where the hook was found missing; a different shell prompt tries again */
  private offPrompt = ''
  private hookTries = 0
  /** hiding the hook line: bytes are held back until its marker */
  private hiding: { held: Uint8Array[]; until: number } | null = null
  private cmd: Running | null = null
  private cancelled = new Set<string>()
  private busy = false
  /** bumped by reset(): waits from an ended session give up */
  private gen = 0
  private nonce = newNonce()

  constructor(deps: TermAgentDeps) {
    this.deps = deps
  }

  /** New session: forget everything learned about the old shell. */
  reset() {
    this.gen++
    this.nonce = newNonce()
    this.busy = false
    this.hook = 'unknown'
    this.carry = new Uint8Array(0)
    this.atPrompt = false
    this.typed = false
    this.lineBuf = ''
    this.unsure = false
    this.offPrompt = ''
    this.hookTries = 0
    this.hiding = null
    if (this.cmd) this.cmd.done = true
    this.cmd = null
    this.cancelled.clear()
  }

  /**
   * Keystrokes the user typed into the terminal. Only Enter, Ctrl-J and
   * Ctrl-C clear `typed`: text typed ahead while a command runs is echoed
   * onto the next prompt, so a new prompt alone does not mean an empty line.
   */
  userInput(data: string) {
    if (TERMINAL_REPLY.test(data)) return
    for (const ch of data) {
      if (SUBMIT.test(ch)) {
        // With HIST_VERIFY / histverify a line with history expansion comes
        // back for editing instead of running: it is not empty yet.
        this.typed = usesHistoryExpansion(this.lineBuf)
        this.atPrompt = false
        this.lineBuf = ''
      } else if (ch === '\x03') {
        // Ctrl-C clears the line
        this.typed = false
        this.atPrompt = false
        this.lineBuf = ''
      } else if (ch === '\x0f') {
        // Ctrl-O runs the line and fills the next prompt from history
        this.typed = true
        this.atPrompt = false
        this.lineBuf = ''
      } else if (ch === '\x04') {
        // Ctrl-D ends input on an empty line, deletes a character otherwise
        this.atPrompt = false
      } else {
        this.typed = true
        if (this.lineBuf.length < 4096) this.lineBuf += ch
      }
    }
  }

  /** Every output chunk, before xterm: returns the bytes to show. */
  filter(chunk: Uint8Array): Uint8Array {
    let data = chunk
    if (this.carry.length) {
      data = new Uint8Array(this.carry.length + chunk.length)
      data.set(this.carry)
      data.set(chunk, this.carry.length)
      this.carry = new Uint8Array(0)
    }
    const shown: Uint8Array[] = []
    let i = 0
    while (i < data.length) {
      const esc = data.indexOf(0x1b, i)
      if (esc < 0) {
        this.consume(data.subarray(i), shown)
        break
      }
      this.consume(data.subarray(i, esc), shown)
      const avail = data.length - esc
      let prefix = true
      for (let k = 0; k < Math.min(avail, MARK_BYTES.length); k++) {
        if (data[esc + k] !== MARK_BYTES[k]) {
          prefix = false
          break
        }
      }
      if (!prefix) {
        this.consume(data.subarray(esc, esc + 1), shown)
        i = esc + 1
        continue
      }
      const end = avail >= MARK_BYTES.length ? data.indexOf(0x07, esc + MARK_BYTES.length) : -1
      if (end < 0) {
        if (avail > 64) {
          // not one of ours after all
          this.consume(data.subarray(esc, esc + 1), shown)
          i = esc + 1
          continue
        }
        this.carry = data.slice(esc)
        break
      }
      const body = new TextDecoder().decode(data.subarray(esc + MARK_BYTES.length, end))
      this.marker(body, shown)
      i = end + 1
    }
    return concat(shown)
  }

  private consume(b: Uint8Array, shown: Uint8Array[]) {
    if (!b.length) return
    this.lastOutputAt = Date.now()
    if (this.hiding) {
      this.hiding.held.push(b.slice())
      return
    }
    shown.push(b)
    const c = this.cmd
    if (!c || c.done) return
    let text = this.decoder.decode(b, { stream: true })
    if (!c.echoDone) {
      const nl = text.indexOf('\n')
      if (nl < 0) return
      c.echoDone = true
      text = text.slice(nl + 1)
    }
    c.out += text
    if (c.out.length > OUTPUT_MAX) {
      c.out = c.out.slice(c.out.length - OUTPUT_MAX)
      c.truncated = true
    }
  }

  private marker(raw: string, shown: Uint8Array[]) {
    // look-alikes printed by programs on the server are dropped and ignored
    if (!raw.startsWith(`${this.nonce};`)) return
    const body = raw.slice(this.nonce.length + 1)
    const hooked = body.startsWith('D')
    if (this.hiding) {
      // The hook line ran: drop its echo, show a notice where the old prompt was.
      this.hiding = null
      this.hook = hooked ? 'on' : 'off'
      const notice = this.deps.hookNotice(hooked)
      shown.push(new TextEncoder().encode(`\r\x1b[2K\x1b[90m${notice}\x1b[0m\r\n`))
    }
    if (!hooked) return
    this.hook = 'on'
    this.atPrompt = true
    const c = this.cmd
    if (c && !c.done) {
      const code = Number(body.split(';')[1])
      c.exitCode = Number.isFinite(code) ? code : null
      c.done = true
    }
  }

  /**
   * Whether the terminal can take a command: nothing typed on the line, no
   * full-screen program, and a prompt (a marker, a prompt-looking line, or
   * a quiet unrecognised line, which then needs the user's approval).
   */
  private idle(): Ready | null {
    const s = this.deps.snapshot()
    if (!s || s.alternate || this.typed) return null
    const quiet = Date.now() - this.lastOutputAt
    if (this.hook === 'on' && this.atPrompt) return quiet >= 200 ? 'prompt' : null
    if (s.afterCursor.trim()) return null
    if (quiet >= 800 && ANY_PROMPT.test(s.beforeCursor)) {
      // the hooked shell is not the one at this prompt any more (sudo -i, su, ssh, mysql)
      if (this.hook === 'on') this.hook = 'unknown'
      return 'prompt'
    }
    // a quiet line we do not recognise; never a question waiting for an answer
    const line = s.beforeCursor.trimEnd()
    if (quiet >= UNSURE_QUIET_MS && line && !ASKS_INPUT.test(line) && !/[:?]$/.test(line)) return 'unsure'
    return null
  }

  /** Why the terminal is not ready, for the model and the card. */
  private notReadyReason(): string {
    const s = this.deps.snapshot()
    if (this.typed) return 'the user has text on the command line; they need to clear it and press Enter'
    if (s?.alternate) return 'a full-screen program (vim, less, top, tmux or screen) has the terminal; the user needs to leave it'
    return 'the terminal did not return to a prompt (a command is still running, or it waits for input)'
  }

  private stopped(id: string, gen: number) {
    return this.cancelled.has(id) || gen !== this.gen
  }

  /** Waits until the terminal can take a command; null = cancelled. Throws after READY_WAIT_MS. */
  private async waitIdle(id: string, gen: number, onState?: (s: TermRunState) => void): Promise<Ready | null> {
    const until = Date.now() + READY_WAIT_MS
    let told = false
    for (;;) {
      if (this.stopped(id, gen)) return null
      const r = this.idle()
      if (r) return r
      if (Date.now() > until) throw new Error(`not typed: ${this.notReadyReason()}`)
      if (!told) {
        onState?.('waiting')
        told = true
      }
      await sleep(POLL_MS)
    }
  }

  /**
   * Waits for the prompt and installs the hook in a bash/zsh shell that does
   * not have it yet. Called before deciding whether a command may run
   * without approval.
   */
  async prepare(id: string, onState?: (s: TermRunState) => void): Promise<void> {
    const gen = this.gen
    const ready = await this.waitIdle(id, gen, onState)
    if (!ready) return
    this.unsure = ready === 'unsure'
    // never type the hook into something we do not recognise as a shell
    if (this.unsure || this.busy) return
    const s = this.deps.snapshot()
    const line = s?.beforeCursor ?? ''
    const shellLike = SHELL_PROMPT.test(line)
    // basic mode was decided at another prompt (mysql>, a slow host): try again here
    if (this.hook === 'off' && shellLike && line !== this.offPrompt && this.hookTries < HOOK_TRIES) this.hook = 'unknown'
    if (this.hook !== 'unknown') return
    if (!shellLike || this.hookTries >= HOOK_TRIES) {
      this.hook = 'off'
      this.offPrompt = line
      return
    }
    this.busy = true
    try {
      this.hiding = { held: [], until: Date.now() + HOOK_WAIT_MS }
      this.atPrompt = false
      this.deps.send(this.typing(hookLine(this.nonce), s))
      while (this.hiding && Date.now() < this.hiding.until && gen === this.gen) await sleep(POLL_MS)
      if (this.hiding) {
        // No marker: not a shell we know. Show what it printed and use basic mode.
        const held = concat(this.hiding.held)
        this.hiding = null
        this.hook = 'off'
        this.flush(held)
      }
      if (this.hook === 'off') {
        // failed tries are limited: shells that do not answer print an error line each time
        this.offPrompt = line
        this.hookTries++
      }
    } finally {
      if (gen === this.gen) this.busy = false
    }
    const again = await this.waitIdle(id, gen, onState)
    this.unsure = again === 'unsure'
  }

  /**
   * One line as keystrokes: wrapped in bracketed paste when the shell asked
   * for it (no key bindings fire inside it), then Enter.
   */
  private typing(line: string, s: TermSnapshot | null): string {
    return s?.bracketedPaste ? `\x1b[200~${line}\x1b[201~\r` : `${line}\r`
  }

  /** Held bytes that must still reach the terminal (set by the owner). */
  flush: (bytes: Uint8Array) => void = () => {}

  /** The last check found a quiet line that is not a known prompt. */
  isUnsure(): boolean {
    return this.unsure
  }

  /** Read-only commands may run without asking only at a recognised, hooked bash/zsh prompt. */
  autoAllowed(): boolean {
    return this.hook === 'on' && this.atPrompt && !this.unsure
  }

  cancel(id: string) {
    this.cancelled.add(id)
    if (this.cancelled.size > 256) this.cancelled = new Set([id])
  }

  /** Types one command line and collects what it prints until the prompt returns. */
  async run(id: string, command: string, opts: { auto?: boolean; onState?: (s: TermRunState) => void } = {}): Promise<TermOutput> {
    const started = Date.now()
    const gen = this.gen
    const result = (over: Partial<TermOutput>): TermOutput => ({
      stdout: '',
      stderr: '',
      exitCode: null,
      signal: null,
      timedOut: false,
      cancelled: false,
      truncated: false,
      durationMs: Date.now() - started,
      ...over,
    })
    if (command.includes('\n') || command.includes('\r')) throw new Error('one line only')
    if (usesHistoryExpansion(command)) throw new Error('not typed: ! or a leading ^ would trigger shell history expansion')
    await this.prepare(id, opts.onState)
    const ready = await this.waitIdle(id, gen, opts.onState)
    if (!ready || gen !== this.gen) return result({ cancelled: true, note: 'cancelled before it was typed' })
    if (this.busy) throw new Error('the terminal is busy with another AI command')
    const marked = this.hook === 'on' && this.atPrompt && ready === 'prompt'
    if (opts.auto && !marked) {
      // decided at a hooked bash/zsh prompt, but the shell there changed (sudo -i, ssh, a REPL)
      throw new Error('the shell at the prompt changed, so the command was not typed; call it again (it will need approval)')
    }
    this.busy = true
    const snap = this.deps.snapshot()
    const promptBefore = snap?.beforeCursor ?? ''
    const c: Running = { id, out: '', echoDone: false, truncated: false, exitCode: null, done: false }
    this.cmd = c
    this.decoder = new TextDecoder()
    this.atPrompt = false
    opts.onState?.('running')
    this.deps.send(this.typing(command, snap))

    let deadline = Date.now() + (opts.auto ? AUTO_TIMEOUT_MS : APPROVED_TIMEOUT_MS)
    let note: string | undefined
    let timedOut = false
    let cancelled = false
    let asking = false
    /** an approved command still runs in the terminal */
    let left = false
    /** output time when `q` was last sent to a pager: once per screen */
    let pagerAt = -1
    try {
      while (!c.done) {
        await sleep(POLL_MS)
        if (c.done) break
        if (gen !== this.gen) {
          cancelled = true
          break
        }
        const quiet = Date.now() - this.lastOutputAt
        const s = this.deps.snapshot()
        const line = s ? s.beforeCursor + s.afterCursor : ''
        // basic mode, or the shell changed under the hook: the prompt came back
        if (s && !s.alternate && c.echoDone && !s.afterCursor.trim()) {
          const same = s.beforeCursor === promptBefore && quiet >= 800
          const other = !marked && quiet >= 2000 && ANY_PROMPT.test(s.beforeCursor)
          const lost = marked && quiet >= 3000 && (s.beforeCursor === promptBefore || ANY_PROMPT.test(s.beforeCursor))
          if (same || other || lost) {
            if (marked) this.hook = 'unknown'
            c.done = true
            break
          }
        }
        // a pager waits for a key: close it once per screen; only the first screen came through
        if (quiet >= 800 && PAGER_LINE.test(line.trim()) && this.lastOutputAt !== pagerAt) {
          pagerAt = this.lastOutputAt
          this.deps.send('q')
          note = 'a pager opened and was closed with q; only the first screen is shown. Disable the pager (--no-pager, | cat).'
        }
        const waitingForUser = quiet >= 300 && ASKS_INPUT.test(line)
        if (waitingForUser !== asking) {
          asking = waitingForUser
          opts.onState?.(asking ? 'input' : 'running')
        }
        if (asking) deadline = Math.min(Math.max(deadline, Date.now() + 30_000), started + INPUT_MAX_MS)
        const stop = this.stopped(id, gen)
        if (stop || Date.now() > deadline) {
          if (stop) cancelled = true
          else timedOut = true
          // A read-only command is stopped. An approved one (apt upgrade, a
          // restart) is left running where the user sees it: killing it
          // halfway could do more harm than letting it finish.
          if (opts.auto) await this.interrupt(c)
          else left = true
          break
        }
      }
    } finally {
      c.done = true
      if (gen === this.gen) {
        this.cmd = null
        this.busy = false
      }
    }
    let out = terminalText(c.out)
    // the prompt that came back is not output
    if (!marked || c.exitCode === null) {
      const lines = out.split('\n')
      if (lines.length && ANY_PROMPT.test(lines[lines.length - 1])) lines.pop()
      out = lines.join('\n')
    }
    const secs = ((Date.now() - started) / 1000) | 0
    if (left) {
      note = `still running in the terminal after ${secs} s (approved commands are not interrupted); output so far is shown. The terminal stays busy until it ends or the user stops it with Ctrl-C.`
      // it is not done: the next command waits for the prompt
      this.atPrompt = false
    } else if (timedOut) note = `still running after ${secs} s: sent q and Ctrl-C to the terminal`
    else if (cancelled) note = 'stopped by the user: sent q and Ctrl-C to the terminal'
    if (!marked && !timedOut && !cancelled) note ??= 'basic terminal mode: the exit code is not known'
    return result({
      stdout: out,
      exitCode: c.exitCode,
      timedOut: timedOut && !left,
      cancelled: cancelled && !left,
      truncated: c.truncated,
      note,
      left,
    })
  }

  /** `q` closes pagers and full-screen tools; Ctrl-C a little later stops the rest. */
  private async interrupt(c: Running) {
    this.deps.send('q')
    await sleep(300)
    if (c.done) return
    // Separate writes: a ^C in the same write would flush the q from the tty queue.
    this.deps.send('\x03')
    const until = Date.now() + 2000
    while (!c.done && Date.now() < until) await sleep(POLL_MS)
  }
}

function concat(parts: Uint8Array[]): Uint8Array {
  if (parts.length === 1) return parts[0]
  const n = parts.reduce((a, p) => a + p.length, 0)
  const out = new Uint8Array(n)
  let o = 0
  for (const p of parts) {
    out.set(p, o)
    o += p.length
  }
  return out
}
