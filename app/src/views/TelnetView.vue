<script setup lang="ts">
import { computed, nextTick, onActivated, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { Terminal } from '@xterm/xterm'
import { FitAddon } from '@xterm/addon-fit'
import {
  ArrowDown,
  ArrowLeft,
  ArrowRight,
  ArrowUp,
  ChevronDown,
  ClipboardPaste,
  Copy,
  Eraser,
  FileDown,
  LoaderCircle,
  Plug,
  ShieldAlert,
  Unplug,
} from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import Field from '@/components/Field.vue'
import StatGrid from '@/components/StatGrid.vue'
import TaskNotice from '@/components/TaskNotice.vue'
import ResultActions from '@/components/ResultActions.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { copyText, pasteText, saveFile } from '@/lib/files'
import { errorMessage, fileStamp, fmtDuration, stripAnsi } from '@/lib/format'
import { intOr } from '@/lib/num'
import { buildReport } from '@/lib/report'
import { useUiStore } from '@/stores/ui'

const { t } = useI18n()
const ui = useUiStore()
const task = useTask('telnet')

const host = ref('')
const port = ref<number | string>(23)
const timeoutMs = ref(5000)
const advancedOpen = ref(false)
const warnOpen = ref(false)
const ctrlArmed = ref(false)
const connectedOnce = ref(false)

const termEl = ref<HTMLDivElement | null>(null)
const term = shallowRef<Terminal | null>(null)
let fit: FitAddon | null = null
let resizeObs: ResizeObserver | null = null
const encoder = new TextEncoder()
const decoder = new TextDecoder()
/** Session transcript: everything received from the server. */
let transcript = ''

const portNum = computed(() => intOr(port.value, 23, 1, 65535))
const canConnect = computed(() => host.value.trim().length > 0)

function remPx() {
  return parseFloat(getComputedStyle(document.documentElement).fontSize) || 16
}

/**
 * Terminal palette from Antigravity tokens (`.term-win` / `.term-body`):
 * always dark, in both themes.
 */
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
    brightBlack: v('--grey-800'),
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
  t0.open(termEl.value!)
  t0.onData((data) => send(data))
  term.value = t0
  t0.writeln(`\x1b[90m${t('telnet.idle')}\x1b[0m`)
  refit()
  resizeObs = new ResizeObserver(() => refit())
  resizeObs.observe(termEl.value!)
})

onActivated(() => nextTick(refit))

onBeforeUnmount(() => {
  resizeObs?.disconnect()
  term.value?.dispose()
})

function refit() {
  try {
    fit?.fit()
  } catch {
    /* container not laid out yet */
  }
}

function send(data: string) {
  if (!task.running) return
  let out = data
  if (ctrlArmed.value && data.length === 1) {
    const c = data.toUpperCase().charCodeAt(0)
    if (c >= 64 && c <= 95) out = String.fromCharCode(c - 64)
    else if (data === ' ') out = '\x00'
    ctrlArmed.value = false
  }
  void task.input(encoder.encode(out)).catch((e) => ui.toast(errorMessage(e), 'error'))
}

function key(seq: string) {
  send(seq)
  term.value?.focus()
}

function requestConnect() {
  if (task.running) {
    void task.stop()
    return
  }
  if (!canConnect.value) return
  warnOpen.value = true
}

function connect() {
  warnOpen.value = false
  const h = host.value.trim()
  const p = portNum.value
  transcript = ''
  connectedOnce.value = true
  const tm = term.value!
  tm.reset()
  // Send the fitted terminal size so the server can lay out its screen.
  refit()
  tm.writeln(`\x1b[90m${t('telnet.connecting')} ${h}:${p}\x1b[0m`)
  void task
    .start(
      `${h}:${p}`,
      { host: h, port: p, timeoutMs: intOr(timeoutMs.value, 5000, 500), cols: tm.cols, rows: tm.rows },
      {
        onLog: (message) => {
          tm.writeln(`\x1b[90m${message}\x1b[0m`)
        },
        onOutput: (bytes) => {
          tm.write(bytes)
          transcript += decoder.decode(bytes, { stream: true })
        },
        onFinished: (f) => {
          if (f.error) tm.writeln(`\r\n\x1b[31m${f.error}\x1b[0m`)
          tm.writeln(`\r\n\x1b[90m[${t('telnet.closed')}]\x1b[0m`)
        },
      },
    )
    .then(() => {
      // start() only fails synchronously when task_start itself is rejected
      if (task.status === 'error' && task.error && !task.taskId) tm.writeln(`\x1b[31m${task.error}\x1b[0m`)
      else tm.focus()
    })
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

const logText = () => stripAnsi(transcript)

async function saveLog() {
  try {
    const header = `Tabalong NetTools - Telnet ${task.target}\n${new Date(task.startedAt ?? Date.now()).toISOString()}\n\n`
    const path = await saveFile(`telnet-${fileStamp()}`, 'txt', header + logText())
    if (path) ui.toast(t('common.exported', { path }), 'success')
  } catch (e) {
    ui.toast(`${t('export.failed')}: ${errorMessage(e)}`, 'error')
  }
}

const report = () =>
  buildReport({
    kind: 'telnet',
    target: task.target,
    startedAt: task.startedAt,
    status: task.status,
    error: task.error,
    items: [],
    summary: task.summary,
    text: logText(),
  })

const stats = computed(() =>
  task.summary
    ? [
        { label: t('telnet.bytesIn'), value: String(task.summary.bytesIn) },
        { label: t('telnet.bytesOut'), value: String(task.summary.bytesOut) },
        { label: t('telnet.duration'), value: fmtDuration(task.summary.durationMs) },
      ]
    : [],
)

const keys = [
  { label: 'esc', seq: '\x1b' },
  { label: 'tab', seq: '\t' },
  { label: 'up', seq: '\x1b[A', icon: ArrowUp },
  { label: 'down', seq: '\x1b[B', icon: ArrowDown },
  { label: 'left', seq: '\x1b[D', icon: ArrowLeft },
  { label: 'right', seq: '\x1b[C', icon: ArrowRight },
]

useToolQuery('telnet', {
  onPrefill(h, p) {
    if (h) host.value = h
    if (p) port.value = p
  },
  onRerun(params) {
    host.value = params.host
    port.value = params.port
    timeoutMs.value = params.timeoutMs
    requestConnect()
  },
})
</script>

<template>
  <div class="mx-auto flex h-full w-full max-w-5xl flex-col gap-3 p-4 medium:p-6">
    <form class="flex flex-col gap-4 rounded-lg bg-surface-container p-4 medium:p-6" novalidate @submit.prevent="requestConnect">
      <div class="flex flex-col gap-4 medium:flex-row medium:items-end">
        <div class="flex min-w-0 flex-1 gap-3">
          <Field :label="t('target.host')" for="tn-host" class="flex-1">
            <Input
              id="tn-host"
              v-model="host"
              class="font-mono"
              :placeholder="t('target.hostPlaceholder')"
              autocapitalize="off"
              autocorrect="off"
              spellcheck="false"
              inputmode="url"
              :disabled="task.running"
            />
          </Field>
          <Field :label="t('target.port')" for="tn-port" class="w-24">
            <Input id="tn-port" v-model="port" class="font-mono" type="number" min="1" max="65535" inputmode="numeric" :disabled="task.running" />
          </Field>
        </div>
        <Button
          type="submit"
          class="medium:min-w-36"
          :disabled="task.stopping || (!task.running && !canConnect)"
        >
          <LoaderCircle v-if="task.stopping" class="animate-spin" />
          <Unplug v-else-if="task.running" />
          <Plug v-else />
          {{ task.running ? t('telnet.disconnect') : t('telnet.connect') }}
        </Button>
      </div>
      <Collapsible v-model:open="advancedOpen">
        <CollapsibleTrigger
          type="button"
          class="state-layer -ml-3 inline-flex min-h-11 items-center gap-1.5 rounded-full px-3 text-sm text-on-surface-variant hover:text-on-surface medium:min-h-9"
        >
          <ChevronDown class="size-4 transition-transform duration-300 ease-out-quint" :class="advancedOpen ? '' : '-rotate-90'" />
          {{ t('common.advanced') }}
        </CollapsibleTrigger>
        <CollapsibleContent class="overflow-hidden data-[state=closed]:animate-collapsible-up data-[state=open]:animate-collapsible-down">
          <div class="grid grid-cols-1 gap-4 border-t border-outline-variant pt-4 min-[420px]:grid-cols-2 medium:grid-cols-4">
            <Field :label="t('telnet.timeout')" for="tn-timeout">
              <Input id="tn-timeout" v-model.number="timeoutMs" class="font-mono" type="number" min="500" step="500" inputmode="numeric" :disabled="task.running" />
            </Field>
          </div>
        </CollapsibleContent>
      </Collapsible>
    </form>

    <TaskNotice v-if="task.status === 'error'" :status="task.status" :error="task.error" />

    <!-- Antigravity `.term-win`: always dark, 12px radius, hairline border -->
    <div class="flex min-h-[16rem] flex-1 flex-col overflow-hidden rounded-[12px] border border-[rgba(var(--grey-50-rgb),.12)] bg-terminal">
      <div class="flex items-center gap-1 border-b border-[rgba(var(--grey-50-rgb),.06)] py-1 pr-1 pl-4 text-terminal-fg">
        <span class="flex min-w-0 items-center gap-2 font-mono text-xs">
          <span class="size-2 shrink-0 rounded-full" :class="task.running ? 'bg-accent-green' : 'bg-[var(--grey-800)]'" />
          {{ task.running ? task.target : t('telnet.idle') }}
        </span>
        <div class="ml-auto flex items-center">
          <button type="button" class="tap inline-flex items-center justify-center rounded-full text-terminal-fg transition-colors hover:bg-[rgba(var(--grey-50-rgb),.08)] hover:text-terminal-hl disabled:opacity-40 medium:min-h-9 medium:min-w-9" :title="t('telnet.copySelection')" :aria-label="t('telnet.copySelection')" @click="copySelection">
            <Copy class="size-4" />
          </button>
          <button type="button" class="tap inline-flex items-center justify-center rounded-full text-terminal-fg transition-colors hover:bg-[rgba(var(--grey-50-rgb),.08)] hover:text-terminal-hl disabled:opacity-40 medium:min-h-9 medium:min-w-9" :disabled="!task.running" :title="t('telnet.paste')" :aria-label="t('telnet.paste')" @click="paste">
            <ClipboardPaste class="size-4" />
          </button>
          <button type="button" class="tap inline-flex items-center justify-center rounded-full text-terminal-fg transition-colors hover:bg-[rgba(var(--grey-50-rgb),.08)] hover:text-terminal-hl disabled:opacity-40 medium:min-h-9 medium:min-w-9" :title="t('telnet.clear')" :aria-label="t('telnet.clear')" @click="clearScreen">
            <Eraser class="size-4" />
          </button>
          <button type="button" class="tap inline-flex items-center justify-center rounded-full text-terminal-fg transition-colors hover:bg-[rgba(var(--grey-50-rgb),.08)] hover:text-terminal-hl disabled:opacity-40 medium:min-h-9 medium:min-w-9" :disabled="!connectedOnce" :title="t('telnet.saveLog')" :aria-label="t('telnet.saveLog')" @click="saveLog">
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
        :disabled="!task.running"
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
        :disabled="!task.running"
        :aria-label="t(`telnet.${k.label}`)"
        @click="key(k.seq)"
      >
        <component :is="k.icon" v-if="k.icon" />
        <template v-else>{{ t(`telnet.${k.label}`) }}</template>
      </Button>
    </div>

    <StatGrid v-if="stats.length" :stats="stats" :title="t('task.summary')" />
    <ResultActions
      v-if="task.status"
      :report="report"
      file-base="telnet"
      :disabled="task.running"
      :save-host="host.trim() || null"
      :save-port="portNum"
    />

    <Dialog v-model:open="warnOpen">
      <DialogContent class="max-w-md">
        <DialogHeader>
          <DialogTitle class="flex items-center gap-2">
            <ShieldAlert class="size-5" :stroke-width="1.7" />
            {{ t('telnet.warnTitle') }}
          </DialogTitle>
          <DialogDescription class="pt-1 leading-relaxed">{{ t('telnet.warnBody') }}</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button variant="outline" @click="warnOpen = false">{{ t('common.cancel') }}</Button>
          <Button @click="connect">{{ t('telnet.warnConfirm') }}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </div>
</template>
