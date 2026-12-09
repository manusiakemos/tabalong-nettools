<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useMediaQuery } from '@vueuse/core'
import StatGrid from '../StatGrid.vue'
import ResultPanel from './ResultPanel.vue'
import IpFlag from '../IpFlag.vue'
import EmptyState from '../EmptyState.vue'
import { Badge } from '@/components/ui/badge'
import { tbl } from './table'
import type { DnsItem, DnsSummary } from '@/lib/ipc'
import { fmtMs } from '@/lib/format'

const props = defineProps<{ items: DnsItem[]; summary: DnsSummary | null; running?: boolean }>()
const { t } = useI18n()
const wide = useMediaQuery('(min-width: 768px)')

/** Only address records carry an IP worth flagging. */
const addrIp = (r: DnsItem) => (r.recordType === 'A' || r.recordType === 'AAAA' ? r.value : null)

const stats = computed(() =>
  props.summary
    ? [
        { label: t('dns.resolver'), value: props.summary.resolver },
        { label: t('dns.records'), value: String(props.summary.count) },
        { label: t('dns.elapsed'), value: fmtMs(props.summary.elapsedMs) },
      ]
    : [],
)
</script>

<template>
  <StatGrid v-if="stats.length" :stats="stats" :title="t('task.summary')" />
  <ResultPanel v-if="items.length || summary" :title="t('tools.dns.name')" :count="items.length">
    <EmptyState v-if="!items.length && !running" :title="t('dns.noRecords')" />
    <div v-else-if="wide" class="overflow-x-auto">
      <table :class="tbl.table">
        <thead>
          <tr>
            <th :class="tbl.th" class="w-20">{{ t('dns.type') }}</th>
            <th :class="tbl.th">{{ t('dns.name') }}</th>
            <th :class="tbl.th" class="w-20 text-right">{{ t('dns.ttl') }}</th>
            <th :class="tbl.th">{{ t('dns.value') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="(r, i) in items" :key="i" :class="tbl.row">
            <td :class="tbl.td"><Badge variant="secondary" class="font-mono">{{ r.recordType }}</Badge></td>
            <td :class="tbl.td" class="break-all">{{ r.name }}</td>
            <td :class="tbl.td" class="text-right">{{ r.ttl }}</td>
            <td :class="tbl.td" class="break-all select-text">{{ r.value }}<IpFlag v-if="addrIp(r)" :ip="addrIp(r)" /></td>
          </tr>
        </tbody>
      </table>
    </div>
    <ul v-else>
      <li v-for="(r, i) in items" :key="i" :class="tbl.card">
        <div class="flex items-center gap-2">
          <Badge variant="secondary" class="font-mono">{{ r.recordType }}</Badge>
          <span class="min-w-0 flex-1 truncate font-mono text-xs text-on-surface-variant">{{ r.name }}</span>
          <span class="font-mono text-xs text-on-surface-variant tabular">TTL {{ r.ttl }}</span>
        </div>
        <p class="font-mono text-sm break-all select-text">{{ r.value }}<IpFlag v-if="addrIp(r)" :ip="addrIp(r)" /></p>
      </li>
    </ul>
  </ResultPanel>
</template>
