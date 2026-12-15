<script setup lang="ts">
import { nextTick, onActivated, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import { ArrowDown, ArrowLeft, ArrowRight, ArrowUp, ClipboardPaste, Copy, Eraser, FileDown } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { copyText, pasteText } from '@/lib/files'
import { errorMessage } from '@/lib/format'
import { useUiStore } from '@/stores/ui'
import type { TermSnapshot } from '@/lib/termAgent'

/**
 * Shared interactive terminal for Telnet and SSH: xterm + fit addon, the
 * Antigravity `.term-win` frame, copy / paste / clear / save-log toolbar and
 * the mobile control-key bar (Ctrl toggle, Esc, Tab, arrows).
 *
 * The parent owns the connection: it receives keystrokes via `data` and the
 * fitted size via `resize`, and writes server output with `write()`.
 */
const props = defineProps<{
  /** connection is open: keystrokes are forwarded */
  active: boolean
  /** shown in the title bar */
  label: string
  /** enables the save-log button */
  canSaveLog: boolean
  /** first line printed when the terminal opens */
  idleText: string
}>()
const emit = defineEmits<{
  data: [data: string]
  resize: [cols: number, rows: number]
  saveLog: []
  selectionChange: []
}>()

const { t } = useI18n()
const ui = useUiStore()

const termEl = ref<HTMLDivElement | null>(null)
const term = shallowRef<Terminal | null>(null)
const ctrlArmed = ref(false)
let fit: FitAddon | null = null
let resizeObs: ResizeObserver | null = null
let lastSize = ''
let resizeTimer = 0

function remPx() {
  return parseFloat(getComputedStyle(document.documentElement).fontSize) || 16
}

/** Terminal palette from Antigravity tokens: always dark, in both themes. */
function termTheme() {
  const css = getComputedStyle(document.documentElement)
  const v = (name: string) => css.getPropertyValue(name).trim()
  return {
    background: v('--grey-1200'),
    foreground: v('--grey-300'),
    cursor: v('--grey-10'),
    cursorAccent: v('--grey-1200'),
    selectionBackground: `rgba(${v('--grey-50-rgb')}, .16)`,
    black: v('--grey-1000'),
    brightBlack: v('--grey-600'),
    white: v('--grey-300'),
    brightWhite: v('--grey-10'),
    blue: v('--term-blue'),
    brightBlue: v('--term-blue'),
    green: v('--term-green'),
    brightGreen: v('--term-green'),
    red: v('--term-red'),
    brightRed: v('--term-red'),
    yellow: v('--accent-yellow'),
    brightYellow: v('--accent-yellow'),
  }
}

onMounted(async () => {
  // xterm measures glyphs once at open(); make sure the bundled mono font is ready.
  try {
    await document.fonts.load(`${Math.round(remPx() * 0.8125)}px "Google Sans Code"`)
  } catch {
    /* fall back to whatever is available */
  }
  if (!termEl.value) return
  const t0 = new Terminal({
    cursorBlink: true,
    convertEol: false,
    scrollback: 5000,
    fontSize: Math.round(remPx() * 0.8125),
    fontFamily: getComputedStyle(document.documentElement).getPropertyValue('--font-mono') || 'monospace',
    lineHeight: 1.25,
    theme: termTheme(),
    allowProposedApi: false,
  })
  fit = new FitAddon()
  t0.loadAddon(fit)
  t0.open(termEl.value)
  t0.onData((data) => send(data))
  t0.onSelectionChange(() => emit('selectionChange'))
  term.value = t0
  t0.writeln(`\x1b[90m${props.idleText}\x1b[0m`)
  refit()
  resizeObs = new ResizeObserver(() => refit())
  resizeObs.observe(termEl.value)
})

onActivated(() => nextTick(refit))

onBeforeUnmount(() => {
  resizeObs?.disconnect()
  clearTimeout(resizeTimer)
  term.value?.dispose()
})

/** Fit to the container and report a changed size (debounced). */
function refit() {
  const tm = term.value
  if (!tm || !fit || !termEl.value?.offsetParent) return
  try {
    fit.fit()
  } catch {
    return
  }
  const size = `${tm.cols}x${tm.rows}`
  if (size === lastSize) return
  lastSize = size
  clearTimeout(resizeTimer)
  resizeTimer = window.setTimeout(() => emit('resize', tm.cols, tm.rows), 150)
}

function send(data: string) {
  if (!props.active) return
  let out = data
  if (ctrlArmed.value && data.length === 1) {
    const c = data.toUpperCase().charCodeAt(0)
    if (c >= 64 && c <= 95) out = String.fromCharCode(c - 64)
    else if (data === ' ') out = '\x00'
    ctrlArmed.value = false
  }
  emit('data', out)
}

function key(seq: string) {
  send(seq)
  term.value?.focus()
}

async function copySelection() {
  const sel = term.value?.getSelection() ?? ''
  if (!sel) {
    ui.toast(t('telnet.nothingSelected'))
    return
  }
  await copyText(sel)
  ui.toast(t('common.copied'), 'success')
}

async function paste() {
  try {
    const text = await pasteText()
    if (text) send(text.replace(/\r?\n/g, '\r'))
    term.value?.focus()
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

function clearScreen() {
  term.value?.clear()
  term.value?.focus()
}

const keys = [
  { label: 'esc', seq: '\x1b' },
  { label: 'tab', seq: '\t' },
  { label: 'up', seq: '\x1b[A', icon: ArrowUp },
  { label: 'down', seq: '\x1b[B', icon: ArrowDown },
  { label: 'left', seq: '\x1b[D', icon: ArrowLeft },
  { label: 'right', seq: '\x1b[C', icon: ArrowRight },
]

defineExpose({
  write: (data: string | Uint8Array) => term.value?.write(data),
  writeln: (line: string) => term.value?.writeln(line),
  /** dim info line */
  info: (line: string) => term.value?.writeln(`\x1b[90m${line}\x1b[0m`),
  /** red error line */
  error: (line: string) => term.value?.writeln(`\r\n\x1b[31m${line}\x1b[0m`),
  reset: () => term.value?.reset(),
  /** the remote shell asked for bracketed paste (pasted lines wait for Enter) */
  bracketedPaste: (): boolean => term.value?.modes.bracketedPasteMode ?? false,
  /** the cursor line and whether a full-screen program is open (AI terminal mode) */
  snapshot: (): TermSnapshot | null => {
    const tm = term.value
    if (!tm) return null
    const b = tm.buffer.active
    const line = b.getLine(b.baseY + b.cursorY)
    return {
      alternate: b.type === 'alternate',
      beforeCursor: line?.translateToString(false, 0, b.cursorX) ?? '',
      afterCursor: line?.translateToString(true, b.cursorX) ?? '',
      bracketedPaste: tm.modes.bracketedPasteMode,
    }
  },
  /** selected text, if any */
  selection: (): string => term.value?.getSelection() ?? '',
  /**
   * Types text as a paste: xterm turns newlines into CR and wraps it in
   * bracketed-paste markers when the remote shell asked for them.
   */
  paste: (text: string) => {
    term.value?.paste(text)
    term.value?.focus()
  },
  focus: () => term.value?.focus(),
  /** fit now and return the size to send on connect */
  size: (): { cols: number; rows: number } => {
    refit()
    return { cols: term.value?.cols ?? 80, rows: term.value?.rows ?? 24 }
  },
  refit: () => nextTick(refit),
})

const toolBtn =
  'tap inline-flex items-center justify-center rounded-full text-terminal-fg transition-colors hover:bg-[rgba(var(--grey-50-rgb),.08)] hover:text-terminal-hl disabled:opacity-40 medium:min-h-9 medium:min-w-9'
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col gap-3">
    <!-- Antigravity `.term-win`: always dark, 12px radius, hairline border -->
    <div class="flex min-h-[16rem] flex-1 flex-col overflow-hidden rounded-[12px] border border-[rgba(var(--grey-50-rgb),.12)] bg-terminal">
      <div class="flex items-center gap-1 border-b border-[rgba(var(--grey-50-rgb),.06)] py-1 pr-1 pl-4 text-terminal-fg">
        <span class="flex min-w-0 items-center gap-2 font-mono text-xs">
          <span class="size-2 shrink-0 rounded-full" :class="active ? 'bg-accent-green' : 'bg-[var(--grey-800)]'" />
          <span class="truncate">{{ label }}</span>
        </span>
        <div class="ml-auto flex shrink-0 items-center">
          <button type="button" :class="toolBtn" :title="t('telnet.copySelection')" :aria-label="t('telnet.copySelection')" @click="copySelection">
            <Copy class="size-4" />
          </button>
          <button type="button" :class="toolBtn" :disabled="!active" :title="t('telnet.paste')" :aria-label="t('telnet.paste')" @click="paste">
            <ClipboardPaste class="size-4" />
          </button>
          <button type="button" :class="toolBtn" :title="t('telnet.clear')" :aria-label="t('telnet.clear')" @click="clearScreen">
            <Eraser class="size-4" />
          </button>
          <button
            type="button"
            :class="toolBtn"
            :disabled="!canSaveLog"
            :title="t('telnet.saveLog')"
            :aria-label="t('telnet.saveLog')"
            @click="emit('saveLog')"
          >
            <FileDown class="size-4" />
          </button>
        </div>
      </div>
      <div ref="termEl" class="min-h-0 flex-1" @click="term?.focus()" />
    </div>

    <!-- Control keys for touch keyboards -->
    <div class="-mx-4 flex gap-2 overflow-x-auto px-4 pb-1 medium:hidden" role="toolbar" :aria-label="t('telnet.ctrl')">
      <Button
        type="button"
        size="sm"
        :variant="ctrlArmed ? 'default' : 'outline'"
        :aria-pressed="ctrlArmed"
        class="shrink-0 font-mono"
        :disabled="!active"
        @click="(ctrlArmed = !ctrlArmed), term?.focus()"
      >
        {{ t('telnet.ctrl') }}
      </Button>
      <Button
        v-for="k in keys"
        :key="k.label"
        type="button"
        size="sm"
        variant="outline"
        class="shrink-0 font-mono"
        :disabled="!active"
        :aria-label="t(`telnet.${k.label}`)"
        @click="key(k.seq)"
      >
        <component :is="k.icon" v-if="k.icon" />
        <template v-else>{{ t(`telnet.${k.label}`) }}</template>
      </Button>
    </div>
  </div>
</template>
