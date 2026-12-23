<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { ChevronDown, RotateCcw, Trash2 } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import EmptyState from '@/components/EmptyState.vue'
import StatGrid from '@/components/StatGrid.vue'
import TaskNotice from '@/components/TaskNotice.vue'
import TaskStatusBadge from '@/components/TaskStatusBadge.vue'
import ResultActions from '@/components/ResultActions.vue'
import PingResults from '@/components/results/PingResults.vue'
import TracerouteResults from '@/components/results/TracerouteResults.vue'
import DnsResults from '@/components/results/DnsResults.vue'
import PortscanResults from '@/components/results/PortscanResults.vue'
import WhoisResults from '@/components/results/WhoisResults.vue'
import IpinfoResults from '@/components/results/IpinfoResults.vue'
import IpinfoNotice from '@/components/results/IpinfoNotice.vue'
import LanscanResults from '@/components/results/LanscanResults.vue'
import HttpbenchResults from '@/components/results/HttpbenchResults.vue'
import WifiResults from '@/components/results/WifiResults.vue'
import WifiNotice from '@/components/results/WifiNotice.vue'
import SpeedtestResults from '@/components/results/SpeedtestResults.vue'
import { isTauri, taskGet, type TaskRow, type SshSummary, type TelnetSummary } from '@/lib/ipc'
import { buildReport } from '@/lib/report'
import { errorMessage, fmtDateTime, fmtDuration, stripAnsi } from '@/lib/format'
import { toolByKind } from '@/lib/tools'
import { useTasksStore } from '@/stores/tasks'
import { useUiStore } from '@/stores/ui'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const tasks = useTasksStore()
const ui = useUiStore()

const row = ref<TaskRow | null>(null)
const loading = ref(false)
const loadError = ref<string | null>(null)

async function load(id: string) {
  if (!isTauri()) return
  loading.value = true
  loadError.value = null
  try {
    row.value = await taskGet(id)
  } catch (e) {
    row.value = null
    loadError.value = errorMessage(e)
  } finally {
    loading.value = false
  }
}

watch(
  () => route.params.id,
  (id) => {
    if (typeof id === 'string' && route.name === 'task') void load(id)
  },
  { immediate: true },
)

const items = computed(() => (row.value?.result?.items ?? []) as never[])
const summary = computed(() => (row.value?.result?.summary ?? null) as never)
const outputText = computed(() => {
  const out = row.value?.result?.output
  if (!out) return ''
  const s = typeof out === 'string' ? out : new TextDecoder().decode(Uint8Array.from(out))
  return stripAnsi(s)
})
const telnetStats = computed(() => {
  const r = row.value
  if (!r?.result?.summary) return []
  if (r.kind === 'ssh') {
    const s = r.result.summary as SshSummary
    return [
      { label: t('ssh.server'), value: `${s.ip}:${s.port}`, ip: s.ip },
      { label: t('ssh.username'), value: s.username },
      { label: t('ssh.authMethod'), value: t(`ssh.auth.${s.authMethod}`) },
      { label: t('ssh.hostKey'), value: s.hostKeyFingerprint },
      { label: t('telnet.bytesIn'), value: String(s.bytesIn) },
      { label: t('telnet.bytesOut'), value: String(s.bytesOut) },
      { label: t('telnet.duration'), value: fmtDuration(s.durationMs) },
    ]
  }
  if (r.kind !== 'telnet') return []
  const s = r.result.summary as TelnetSummary
  return [
    { label: t('telnet.bytesIn'), value: String(s.bytesIn) },
    { label: t('telnet.bytesOut'), value: String(s.bytesOut) },
    { label: t('telnet.duration'), value: fmtDuration(s.durationMs) },
  ]
})

/** Tools with their own error codes explain them in their own notice. */
const notice = computed(() => (row.value?.kind === 'wifi' ? WifiNotice : row.value?.kind === 'ipinfo' ? IpinfoNotice : TaskNotice))
const storedLogs = computed(() => row.value?.result?.logs ?? [])

/** Nested params (SSH `auth`) shown as `key=value` pairs. Secrets are never stored. */
const SECRET_KEYS = new Set(['password', 'privateKey', 'passphrase'])
function paramText(v: unknown): string {
  if (Array.isArray(v)) return v.join(', ')
  if (v && typeof v === 'object') {
    return Object.entries(v as Record<string, unknown>)
      .filter(([k, x]) => !SECRET_KEYS.has(k) && x !== undefined && x !== null && x !== '')
      .map(([k, x]) => `${k}=${String(x)}`)
      .join(', ')
  }
  return String(v)
}

const paramsList = computed(() => {
  const p = row.value?.params as Record<string, unknown> | undefined
  if (!p) return []
  return Object.entries(p)
    .filter(([, v]) => v !== undefined && v !== null && v !== '')
    .map(([k, v]) => [k, paramText(v)] as const)
})

const report = () => {
  const r = row.value!
  return buildReport({
    kind: r.kind,
    target: r.target,
    startedAt: r.startedAt,
    status: r.status,
    error: r.result?.error ?? null,
    items: r.result?.items ?? [],
    summary: r.result?.summary ?? null,
    text: outputText.value || undefined,
    logs: r.result?.logs,
    truncated: r.result?.truncated,
  })
}

function rerun() {
  if (!row.value) return
  void router.push({ name: toolByKind(row.value.kind).route, query: { rerun: row.value.id } })
}

async function remove() {
  if (!row.value) return
  const ok = await ui.confirm({
    title: t('tasks.deleteTitle'),
    description: t('tasks.deleteBody'),
    confirmLabel: t('common.delete'),
    destructive: true,
  })
  if (!ok) return
  try {
    await tasks.remove(row.value.id)
    ui.toast(t('tasks.deleted'), 'success')
    void router.replace({ name: 'tasks' })
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}
</script>

<template>
  <div class="mx-auto flex w-full max-w-5xl flex-col gap-4 p-4 medium:gap-5 medium:p-6">
    <EmptyState v-if="!row && !loading" :title="t('tasks.notFound')" :hint="loadError ?? undefined" />

    <template v-if="row">
      <section class="flex flex-col gap-5 rounded-lg bg-surface-container p-5 medium:p-6">
        <div class="flex items-start gap-4">
          <span class="inline-flex size-12 shrink-0 items-center justify-center rounded-full bg-surface shadow-sm ring-1 ring-outline-variant">
            <component :is="toolByKind(row.kind).icon" class="size-5" :stroke-width="1.6" />
          </span>
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-2">
              <h2 class="text-xl">{{ t(`tools.${row.kind}.name`) }}</h2>
              <TaskStatusBadge :status="row.status" />
            </div>
            <p class="mt-1 font-mono text-sm break-all text-on-surface-variant select-text">{{ row.target }}</p>
          </div>
        </div>
        <dl class="grid grid-cols-2 gap-x-6 gap-y-3 text-sm medium:grid-cols-4">
          <div>
            <dt class="text-xs text-on-surface-variant">{{ t('tasks.started') }}</dt>
            <dd class="mt-0.5 tabular">{{ fmtDateTime(row.startedAt) }}</dd>
          </div>
          <div>
            <dt class="text-xs text-on-surface-variant">{{ t('tasks.duration') }}</dt>
            <dd class="mt-0.5 font-mono tabular">{{ fmtDuration(row.durationMs) }}</dd>
          </div>
        </dl>
        <details v-if="paramsList.length" class="group text-sm">
          <summary
            class="state-layer -ml-3 inline-flex min-h-11 cursor-pointer list-none items-center gap-1.5 rounded-full px-3 text-on-surface-variant hover:text-on-surface medium:min-h-9 [&::-webkit-details-marker]:hidden"
          >
            <ChevronDown class="size-4 -rotate-90 transition-transform duration-300 ease-out-quint group-open:rotate-0" />
            {{ t('tasks.params') }}
          </summary>
          <dl class="mt-2 grid gap-x-6 gap-y-1.5 rounded-md bg-surface px-5 py-4 font-mono text-xs medium:grid-cols-2">
            <div v-for="[k, v] in paramsList" :key="k" class="flex gap-3">
              <dt class="text-on-surface-variant">{{ k }}</dt>
              <dd class="break-all">{{ v }}</dd>
            </div>
          </dl>
        </details>
        <div class="flex flex-wrap items-center gap-2 border-t border-outline-variant pt-4">
          <Button size="sm" :disabled="row.status === 'running'" @click="rerun">
            <RotateCcw />
            {{ t('tasks.rerun') }}
          </Button>
          <ResultActions :report="report" :file-base="row.kind" show-share />
          <Button size="sm" variant="ghost" class="ml-auto" @click="remove">
            <Trash2 />
            {{ t('common.delete') }}
          </Button>
        </div>
      </section>

      <p
        v-if="row.result?.truncated"
        role="note"
        class="flex gap-3 rounded-md bg-surface-container px-5 py-3 text-sm text-on-surface-variant"
      >
        {{ t('tasks.truncated') }}
      </p>

      <component
        :is="notice"
        v-if="row.status === 'error' || row.status === 'cancelled' || storedLogs.length"
        :status="row.status === 'error' || row.status === 'cancelled' ? row.status : null"
        :error="row.result?.error ?? null"
        :logs="storedLogs"
      />

      <PingResults v-if="row.kind === 'ping'" :items="items" :summary="summary" />
      <TracerouteResults v-else-if="row.kind === 'traceroute'" :items="items" :summary="summary" />
      <DnsResults v-else-if="row.kind === 'dns'" :items="items" :summary="summary" />
      <PortscanResults v-else-if="row.kind === 'portscan'" :items="items" :summary="summary" />
      <WhoisResults v-else-if="row.kind === 'whois'" :items="items" :summary="summary" :query="row.target" />
      <IpinfoResults v-else-if="row.kind === 'ipinfo'" :items="items" :summary="summary" />
      <LanscanResults v-else-if="row.kind === 'lanscan'" :items="items" :summary="summary" :status="row.status" />
      <HttpbenchResults v-else-if="row.kind === 'httpbench'" :items="items" :summary="summary" />
      <WifiResults v-else-if="row.kind === 'wifi'" :items="items" />
      <SpeedtestResults v-else-if="row.kind === 'speedtest'" :items="items" :summary="summary" />
      <template v-else-if="row.kind === 'telnet' || row.kind === 'ssh'">
        <StatGrid v-if="telnetStats.length" :stats="telnetStats" :title="t('task.summary')" />
        <p v-if="row.kind === 'ssh'" role="note" class="flex gap-3 rounded-md bg-surface-container px-5 py-3 text-sm text-on-surface-variant">
          {{ t('tasks.sshOutputNotStored') }}
        </p>
        <!-- Antigravity `.codebox`: always dark in both themes -->
        <section v-else-if="outputText" class="overflow-hidden rounded-lg border border-[rgba(var(--grey-50-rgb),.08)] bg-terminal">
          <div class="border-b border-[rgba(var(--grey-50-rgb),.08)] px-5 py-2.5 font-mono text-xs text-terminal-fg">
            {{ t('tasks.output') }}
          </div>
          <pre class="max-h-[60vh] overflow-auto px-5 py-4 font-mono text-xs leading-relaxed whitespace-pre-wrap text-terminal-hl select-text">{{ outputText }}</pre>
        </section>
      </template>
    </template>
  </div>
</template>
