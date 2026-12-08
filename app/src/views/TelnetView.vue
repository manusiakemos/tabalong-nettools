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

onMounted(() => {
  const t0 = new Terminal({
    cursorBlink: true,
    convertEol: false,
    scrollback: 5000,
    fontSize: Math.round(remPx() * 0.8125),
    fontFamily: getComputedStyle(document.documentElement).getPropertyValue('--font-mono') || 'monospace',
    theme: {
      background: '#101315',
      foreground: '#d9dee2',
      cursor: '#5fd4c4',
      selectionBackground: '#2f5d59',
    },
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
  <div class="mx-auto flex h-full w-full max-w-5xl flex-col gap-3 p-4 md:p-6">
    <form class="flex flex-col gap-3 rounded-lg border bg-card p-3 md:p-4" novalidate @submit.prevent="requestConnect">
      <div class="flex flex-col gap-3 sm:flex-row sm:items-end">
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
          class="sm:w-36"
          :variant="task.running ? 'destructive' : 'default'"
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
          class="tap -mx-1 flex items-center gap-1.5 rounded-md px-1 text-sm text-muted-foreground hover:text-foreground md:min-h-8"
        >
          <ChevronDown class="size-4 transition-transform" :class="advancedOpen ? '' : '-rotate-90'" />
          {{ t('common.advanced') }}
        </CollapsibleTrigger>
        <CollapsibleContent class="overflow-hidden">
          <div class="grid grid-cols-2 gap-3 border-t pt-3 sm:grid-cols-4">
            <Field :label="t('telnet.timeout')" for="tn-timeout">
              <Input id="tn-timeout" v-model.number="timeoutMs" class="font-mono" type="number" min="500" step="500" inputmode="numeric" :disabled="task.running" />
            </Field>
          </div>
        </CollapsibleContent>
      </Collapsible>
    </form>

    <TaskNotice v-if="task.status === 'error'" :status="task.status" :error="task.error" />

    <div class="flex min-h-[16rem] flex-1 flex-col overflow-hidden rounded-lg border bg-[#101315]">
      <div class="flex items-center gap-1 border-b border-white/10 px-2 py-1 text-[#9aa4ab]">
        <span class="flex items-center gap-2 px-1 font-mono text-xs">
          <span class="size-2 rounded-full" :class="task.running ? 'bg-emerald-400' : 'bg-white/25'" />
          {{ task.running ? task.target : t('telnet.idle') }}
        </span>
        <div class="ml-auto flex items-center">
          <button type="button" class="tap inline-flex items-center justify-center rounded hover:bg-white/10 md:min-h-8 md:min-w-8" :title="t('telnet.copySelection')" :aria-label="t('telnet.copySelection')" @click="copySelection">
            <Copy class="size-4" />
          </button>
          <button type="button" class="tap inline-flex items-center justify-center rounded hover:bg-white/10 disabled:opacity-40 md:min-h-8 md:min-w-8" :disabled="!task.running" :title="t('telnet.paste')" :aria-label="t('telnet.paste')" @click="paste">
            <ClipboardPaste class="size-4" />
          </button>
          <button type="button" class="tap inline-flex items-center justify-center rounded hover:bg-white/10 md:min-h-8 md:min-w-8" :title="t('telnet.clear')" :aria-label="t('telnet.clear')" @click="clearScreen">
            <Eraser class="size-4" />
          </button>
          <button type="button" class="tap inline-flex items-center justify-center rounded hover:bg-white/10 disabled:opacity-40 md:min-h-8 md:min-w-8" :disabled="!connectedOnce" :title="t('telnet.saveLog')" :aria-label="t('telnet.saveLog')" @click="saveLog">
            <FileDown class="size-4" />
          </button>
        </div>
      </div>
      <div ref="termEl" class="min-h-0 flex-1" @click="term?.focus()" />
    </div>

    <!-- Control keys for touch keyboards -->
    <div class="flex gap-1.5 overflow-x-auto md:hidden" role="toolbar" :aria-label="t('telnet.ctrl')">
      <Button
        type="button"
        size="sm"
        :variant="ctrlArmed ? 'default' : 'outline'"
        :aria-pressed="ctrlArmed"
        class="font-mono"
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
        class="font-mono"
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
            <ShieldAlert class="size-5 text-warning" />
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
