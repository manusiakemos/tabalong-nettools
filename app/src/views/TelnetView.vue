<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ChevronDown, LoaderCircle, Plug, ShieldAlert, Unplug } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import Field from '@/components/Field.vue'
import StatGrid from '@/components/StatGrid.vue'
import TaskNotice from '@/components/TaskNotice.vue'
import ResultActions from '@/components/ResultActions.vue'
import TerminalPanel from '@/components/TerminalPanel.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { saveFile } from '@/lib/files'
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
const connectedOnce = ref(false)

const terminal = ref<InstanceType<typeof TerminalPanel> | null>(null)
const encoder = new TextEncoder()
const decoder = new TextDecoder()
/** Session transcript: everything received from the server. */
let transcript = ''

const portNum = computed(() => intOr(port.value, 23, 1, 65535))
const canConnect = computed(() => host.value.trim().length > 0)

function onData(data: string) {
  if (!task.running) return
  void task.input(encoder.encode(data)).catch((e) => ui.toast(errorMessage(e), 'error'))
}

/** NAWS update when the terminal is resized during a session. */
function onResize(cols: number, rows: number) {
  void task.resize(cols, rows).catch(() => {})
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
  const tm = terminal.value
  if (!tm) return
  const h = host.value.trim()
  const p = portNum.value
  transcript = ''
  connectedOnce.value = true
  tm.reset()
  // Send the fitted terminal size so the server can lay out its screen.
  const { cols, rows } = tm.size()
  tm.info(`${t('telnet.connecting')} ${h}:${p}`)
  void task
    .start(
      `${h}:${p}`,
      { host: h, port: p, timeoutMs: intOr(timeoutMs.value, 5000, 500), cols, rows },
      {
        onLog: (message) => tm.info(message),
        onOutput: (bytes) => {
          tm.write(bytes)
          transcript += decoder.decode(bytes, { stream: true })
        },
        onFinished: (f) => {
          if (f.error) tm.error(f.error)
          tm.info(`\r\n[${t('telnet.closed')}]`)
        },
      },
    )
    .then(() => {
      // start() only fails synchronously when task_start itself is rejected
      if (task.status === 'error' && task.error && !task.taskId) tm.error(task.error)
      else tm.focus()
    })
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

    <TerminalPanel
      ref="terminal"
      :active="task.running"
      :label="task.running ? task.target : t('telnet.idle')"
      :can-save-log="connectedOnce"
      :idle-text="t('telnet.idle')"
      @data="onData"
      @resize="onResize"
      @save-log="saveLog"
    />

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
