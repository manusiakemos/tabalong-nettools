<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { RotateCcw, Trash2 } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import EmptyState from '@/components/EmptyState.vue'
import StatGrid from '@/components/StatGrid.vue'
import TaskNotice from '@/components/TaskNotice.vue'
import TaskStatusBadge from '@/components/TaskStatusBadge.vue'
import ResultActions from '@/components/ResultActions.vue'
import ResultPanel from '@/components/results/ResultPanel.vue'
import PingResults from '@/components/results/PingResults.vue'
import TracerouteResults from '@/components/results/TracerouteResults.vue'
import DnsResults from '@/components/results/DnsResults.vue'
import PortscanResults from '@/components/results/PortscanResults.vue'
import WhoisResults from '@/components/results/WhoisResults.vue'
import LanscanResults from '@/components/results/LanscanResults.vue'
import { isTauri, taskGet, type TaskRow, type TelnetSummary } from '@/lib/ipc'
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
  if (row.value?.kind !== 'telnet' || !row.value.result?.summary) return []
  const s = row.value.result.summary as TelnetSummary
  return [
    { label: t('telnet.bytesIn'), value: String(s.bytesIn) },
    { label: t('telnet.bytesOut'), value: String(s.bytesOut) },
    { label: t('telnet.duration'), value: fmtDuration(s.durationMs) },
  ]
})

const storedLogs = computed(() => row.value?.result?.logs ?? [])

const paramsList = computed(() => {
  const p = row.value?.params as Record<string, unknown> | undefined
  if (!p) return []
  return Object.entries(p)
    .filter(([, v]) => v !== undefined && v !== null && v !== '')
    .map(([k, v]) => [k, Array.isArray(v) ? v.join(', ') : String(v)] as const)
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
  <div class="mx-auto flex w-full max-w-5xl flex-col gap-4 p-4 md:p-6">
    <EmptyState v-if="!row && !loading" :title="t('tasks.notFound')" :hint="loadError ?? undefined" />

    <template v-if="row">
      <section class="flex flex-col gap-3 rounded-lg border bg-card p-4">
        <div class="flex items-start gap-3">
          <span class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary">
            <component :is="toolByKind(row.kind).icon" class="size-5" />
          </span>
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-center gap-2">
              <h2 class="font-semibold">{{ t(`tools.${row.kind}.name`) }}</h2>
              <TaskStatusBadge :status="row.status" />
            </div>
            <p class="font-mono text-sm break-all select-text">{{ row.target }}</p>
          </div>
        </div>
        <dl class="grid grid-cols-2 gap-x-6 gap-y-2 text-sm sm:grid-cols-4">
          <div>
            <dt class="text-xs text-muted-foreground">{{ t('tasks.started') }}</dt>
            <dd class="tabular">{{ fmtDateTime(row.startedAt) }}</dd>
          </div>
          <div>
            <dt class="text-xs text-muted-foreground">{{ t('tasks.duration') }}</dt>
            <dd class="font-mono tabular">{{ fmtDuration(row.durationMs) }}</dd>
          </div>
        </dl>
        <details class="text-sm">
          <summary class="tap flex cursor-pointer items-center text-muted-foreground md:min-h-8">{{ t('tasks.params') }}</summary>
          <dl class="mt-1 grid gap-x-6 gap-y-1 font-mono text-xs sm:grid-cols-2">
            <div v-for="[k, v] in paramsList" :key="k" class="flex gap-2">
              <dt class="text-muted-foreground">{{ k }}</dt>
              <dd class="break-all">{{ v }}</dd>
            </div>
          </dl>
        </details>
        <div class="flex flex-wrap gap-2 border-t pt-3">
          <Button size="sm" :disabled="row.status === 'running'" @click="rerun">
            <RotateCcw />
            {{ t('tasks.rerun') }}
          </Button>
          <ResultActions :report="report" :file-base="row.kind" show-share />
          <Button size="sm" variant="ghost" class="ml-auto text-destructive hover:bg-destructive/5 hover:text-destructive" @click="remove">
            <Trash2 />
            {{ t('common.delete') }}
          </Button>
        </div>
      </section>

      <p
        v-if="row.result?.truncated"
        role="note"
        class="rounded-md bg-muted px-3 py-2 text-xs text-muted-foreground"
      >
        {{ t('tasks.truncated') }}
      </p>

      <TaskNotice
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
      <LanscanResults v-else-if="row.kind === 'lanscan'" :items="items" :summary="summary" />
      <template v-else-if="row.kind === 'telnet'">
        <StatGrid v-if="telnetStats.length" :stats="telnetStats" :title="t('task.summary')" />
        <ResultPanel v-if="outputText" :title="t('tasks.output')">
          <pre class="max-h-[60vh] overflow-auto bg-[#101315] px-4 py-3 font-mono text-xs leading-relaxed whitespace-pre-wrap text-[#d9dee2] select-text">{{ outputText }}</pre>
        </ResultPanel>
      </template>
    </template>
  </div>
</template>
