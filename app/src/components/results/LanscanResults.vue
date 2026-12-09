<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useMediaQuery } from '@vueuse/core'
import StatGrid from '../StatGrid.vue'
import ResultPanel from './ResultPanel.vue'
import EmptyState from '../EmptyState.vue'
import { Badge } from '@/components/ui/badge'
import { tbl } from './table'
import type { LanscanItem, LanscanSummary } from '@/lib/ipc'
import { fmtDuration, fmtMs } from '@/lib/format'
import { sortByIp } from '@/lib/report'

const props = defineProps<{ items: LanscanItem[]; summary: LanscanSummary | null; running?: boolean }>()
const { t } = useI18n()
const wide = useMediaQuery('(min-width: 768px)')

const devices = computed(() => sortByIp(props.items))
const stats = computed(() => {
  const s = props.summary
  if (!s) return []
  return [
    { label: t('lanscan.subnet'), value: s.subnet },
    { label: t('lanscan.scanned'), value: String(s.scanned) },
    { label: t('lanscan.found'), value: String(s.found) },
    { label: t('lanscan.elapsed'), value: fmtDuration(s.elapsedMs) },
  ]
})
</script>

<template>
  <StatGrid v-if="stats.length" :stats="stats" :title="t('task.summary')" />
  <ResultPanel v-if="items.length || summary" :title="t('tools.lanscan.name')" :count="items.length">
    <EmptyState v-if="!items.length && !running" :title="t('lanscan.noDevices')" />
    <div v-else-if="wide" class="max-h-[60vh] overflow-auto">
      <table :class="tbl.table">
        <thead>
          <tr>
            <th :class="tbl.th">{{ t('lanscan.ip') }}</th>
            <th :class="tbl.th">{{ t('lanscan.hostname') }}</th>
            <th :class="tbl.th">{{ t('lanscan.mac') }}</th>
            <th :class="tbl.th" class="text-right">{{ t('lanscan.rtt') }}</th>
            <th :class="tbl.th">{{ t('lanscan.services') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="d in devices" :key="d.ip" :class="[tbl.row, d.isSelf ? 'bg-surface-container' : '']">
            <td :class="tbl.td" class="font-medium">
              {{ d.ip }}
              <Badge v-if="d.isSelf" variant="default" class="ml-1.5 font-sans">{{ t('lanscan.self') }}</Badge>
            </td>
            <td :class="tbl.td" class="break-all">{{ d.hostname || '-' }}</td>
            <td :class="tbl.td" class="uppercase">{{ d.mac || '-' }}</td>
            <td :class="tbl.td" class="text-right">{{ fmtMs(d.rttMs) }}</td>
            <td :class="tbl.td">
              <div class="flex flex-wrap gap-1">
                <Badge v-for="s in d.services" :key="s" variant="secondary" class="font-mono">{{ s }}</Badge>
                <span v-if="!d.services.length" class="text-on-surface-variant">-</span>
              </div>
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    <ul v-else class="max-h-[65vh] overflow-auto">
      <li v-for="d in devices" :key="d.ip" :class="tbl.card">
        <div class="flex items-baseline gap-3">
          <span class="font-mono font-medium tabular">{{ d.ip }}</span>
          <Badge v-if="d.isSelf" variant="default">{{ t('lanscan.self') }}</Badge>
          <span class="ml-auto font-mono text-xs text-on-surface-variant tabular">{{ fmtMs(d.rttMs) }}</span>
        </div>
        <p v-if="d.hostname" class="truncate text-sm">{{ d.hostname }}</p>
        <p v-if="d.mac" class="font-mono text-xs text-on-surface-variant uppercase">{{ d.mac }}</p>
        <div v-if="d.services.length" class="flex flex-wrap gap-1 pt-0.5">
          <Badge v-for="s in d.services" :key="s" variant="secondary" class="font-mono">{{ s }}</Badge>
        </div>
      </li>
    </ul>
  </ResultPanel>
</template>
