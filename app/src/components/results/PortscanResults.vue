<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useMediaQuery } from '@vueuse/core'
import StatGrid from '../StatGrid.vue'
import ResultPanel from './ResultPanel.vue'
import EmptyState from '../EmptyState.vue'
import { Badge } from '@/components/ui/badge'
import { Switch } from '@/components/ui/switch'
import { Label } from '@/components/ui/label'
import { tbl, MAX_ROWS } from './table'
import type { PortscanItem, PortscanSummary, PortState } from '@/lib/ipc'
import { fmtDuration, fmtMs } from '@/lib/format'

const props = defineProps<{ items: PortscanItem[]; summary: PortscanSummary | null; running?: boolean }>()
const { t } = useI18n()
const wide = useMediaQuery('(min-width: 768px)')
const openOnly = ref(true)

/**
 * Items, plus any open port that is only known from `summary.openPorts`
 * (large scans stream open ports only; older stored results may lack items).
 */
const allItems = computed<PortscanItem[]>(() => {
  const open = props.summary?.openPorts ?? []
  if (!open.length) return props.items
  const seen = new Set(props.items.map((i) => i.port))
  const extra = open.filter((p) => !seen.has(p)).map((port) => ({ port, state: 'open' as const }))
  return extra.length ? [...props.items, ...extra] : props.items
})

const filtered = computed(() => {
  const list = openOnly.value ? allItems.value.filter((i) => i.state === 'open') : allItems.value
  return [...list].sort((a, b) => a.port - b.port)
})
/** More than 1024 ports scanned: closed/filtered rows were not streamed. */
const openOnlyStreamed = computed(() => !!props.summary && props.summary.scanned > 1024)
const rows = computed(() => filtered.value.slice(0, MAX_ROWS))
const openCount = computed(() =>
  Math.max(allItems.value.filter((i) => i.state === 'open').length, props.summary?.open ?? 0),
)

const stats = computed(() => {
  const s = props.summary
  if (!s) return []
  return [
    { label: t('portscan.ip'), value: s.ip, ip: s.ip },
    { label: t('portscan.scanned'), value: String(s.scanned) },
    { label: t('portscan.state.open'), value: String(s.open), tone: (s.open ? 'good' : 'default') as 'good' | 'default' },
    { label: t('portscan.state.closed'), value: String(s.closed) },
    { label: t('portscan.state.filtered'), value: String(s.filtered) },
    { label: t('portscan.elapsed'), value: fmtDuration(s.elapsedMs) },
  ]
})

const variant = (s: PortState) => (s === 'open' ? 'success' : s === 'filtered' ? 'warning' : 'muted')
</script>

<template>
  <StatGrid v-if="stats.length" :stats="stats" :title="t('task.summary')" />
  <ResultPanel
    v-if="items.length || summary"
    :title="t('tools.portscan.name')"
    :count="filtered.length"
    :shown="rows.length"
  >
    <template #toolbar>
      <Switch id="ps-open-only" v-model="openOnly" />
      <Label for="ps-open-only" class="text-xs text-on-surface-variant">
        {{ t('portscan.openOnly') }} ({{ openCount }})
      </Label>
    </template>
    <p v-if="openOnlyStreamed && !openOnly" class="border-b px-4 py-2 text-xs text-on-surface-variant">
      {{ t('portscan.openOnlyStreamed') }}
    </p>
    <EmptyState v-if="!rows.length && !running" :title="t('portscan.noOpen')" />
    <div v-else-if="wide" class="max-h-[60vh] overflow-auto">
      <table :class="tbl.table">
        <thead>
          <tr>
            <th :class="tbl.th" class="w-20">{{ t('portscan.port') }}</th>
            <th :class="tbl.th" class="w-28">{{ t('portscan.stateLabel') }}</th>
            <th :class="tbl.th" class="w-36">{{ t('portscan.service') }}</th>
            <th :class="tbl.th" class="w-24 text-right">{{ t('portscan.rtt') }}</th>
            <th :class="tbl.th">{{ t('portscan.banner') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="r in rows" :key="r.port" :class="tbl.row">
            <td :class="tbl.td" class="font-medium">{{ r.port }}</td>
            <td :class="tbl.td"><Badge :variant="variant(r.state)">{{ t(`portscan.state.${r.state}`) }}</Badge></td>
            <td :class="tbl.td">{{ r.service || '-' }}</td>
            <td :class="tbl.td" class="text-right">{{ fmtMs(r.rttMs) }}</td>
            <td :class="tbl.td" class="max-w-0 truncate text-xs text-on-surface-variant" :title="r.banner ?? ''">
              {{ r.banner || '' }}
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    <ul v-else class="max-h-[65vh] overflow-auto">
      <li v-for="r in rows" :key="r.port" :class="tbl.card">
        <div class="flex items-center gap-3">
          <span class="w-14 font-mono font-medium tabular">{{ r.port }}</span>
          <span class="min-w-0 flex-1 truncate text-sm">{{ r.service || '-' }}</span>
          <Badge :variant="variant(r.state)">{{ t(`portscan.state.${r.state}`) }}</Badge>
        </div>
        <p v-if="r.banner" class="line-clamp-2 font-mono text-xs break-all text-on-surface-variant">{{ r.banner }}</p>
      </li>
    </ul>
  </ResultPanel>
</template>
