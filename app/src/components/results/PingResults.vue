<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import StatGrid, { type Stat } from '../StatGrid.vue'
import ResultPanel from './ResultPanel.vue'
import IpFlag from '../IpFlag.vue'
import { tbl, MAX_ROWS } from './table'
import type { PingItem, PingSummary } from '@/lib/ipc'
import { fmtMs, fmtPct } from '@/lib/format'

const props = defineProps<{ items: PingItem[]; summary: PingSummary | null; running?: boolean }>()
const { t } = useI18n()

/** Live stats while running; replaced by the backend summary when finished. */
const stats = computed<Stat[]>(() => {
  let s = props.summary
  if (!s && props.items.length) {
    const ok = props.items.filter((i) => i.ok && typeof i.rttMs === 'number')
    const rtts = ok.map((i) => i.rttMs as number)
    const sent = props.items.length
    const avg = rtts.length ? rtts.reduce((a, b) => a + b, 0) / rtts.length : null
    let jitter: number | null = null
    if (rtts.length > 1) {
      let d = 0
      for (let i = 1; i < rtts.length; i++) d += Math.abs(rtts[i] - rtts[i - 1])
      jitter = d / (rtts.length - 1)
    }
    s = {
      ip: props.items[0].ip,
      method: props.items[0].method,
      sent,
      received: ok.length,
      lossPct: ((sent - ok.length) / sent) * 100,
      minMs: rtts.length ? Math.min(...rtts) : null,
      avgMs: avg,
      maxMs: rtts.length ? Math.max(...rtts) : null,
      jitterMs: jitter,
    }
  }
  if (!s) return []
  return [
    { label: t('ping.sent'), value: String(s.sent) },
    { label: t('ping.received'), value: String(s.received) },
    {
      label: t('ping.loss'),
      value: fmtPct(s.lossPct),
      tone: s.lossPct === 0 ? 'good' : s.lossPct >= 100 ? 'bad' : 'warn',
    },
    { label: t('ping.min'), value: fmtMs(s.minMs) },
    { label: t('ping.avg'), value: fmtMs(s.avgMs) },
    { label: t('ping.max'), value: fmtMs(s.maxMs) },
    { label: t('ping.jitter'), value: fmtMs(s.jitterMs) },
    { label: t('ping.ip'), value: s.ip, ip: s.ip },
    { label: t('ping.method'), value: s.method.toUpperCase() },
  ]
})

const rows = computed(() => (props.items.length > MAX_ROWS ? props.items.slice(-MAX_ROWS) : props.items))
</script>

<template>
  <StatGrid v-if="stats.length" :stats="stats" :title="t('task.summary')" />
  <ResultPanel v-if="items.length" :title="t('tools.ping.name')" :count="items.length" :shown="rows.length">
    <div class="max-h-[60vh] overflow-auto">
      <table :class="tbl.table">
        <thead>
          <tr>
            <th :class="tbl.th" class="w-14">{{ t('ping.seq') }}</th>
            <th :class="tbl.th">{{ t('ping.ip') }}</th>
            <th :class="tbl.th" class="hidden medium:table-cell">{{ t('ping.method') }}</th>
            <th :class="tbl.th" class="hidden medium:table-cell">{{ t('ping.bytes') }}</th>
            <th :class="tbl.th">{{ t('ping.ttl') }}</th>
            <th :class="tbl.th" class="text-right">{{ t('ping.rtt') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="i in rows" :key="i.seq" :class="tbl.row">
            <td :class="tbl.td" class="text-on-surface-variant">{{ i.seq }}</td>
            <td :class="tbl.td" class="max-w-[10rem] truncate medium:max-w-none">{{ i.ip }}<IpFlag :ip="i.ip" /></td>
            <td :class="tbl.td" class="hidden uppercase medium:table-cell">{{ i.method }}</td>
            <td :class="tbl.td" class="hidden medium:table-cell">{{ i.bytes ?? '-' }}</td>
            <td :class="tbl.td">{{ i.ttl ?? '-' }}</td>
            <td
              :class="[tbl.td, i.ok ? '' : 'text-error']"
              class="max-w-[12rem] truncate text-right"
              :title="i.ok ? undefined : i.note || t('ping.timeoutRow')"
            >
              {{ i.ok ? fmtMs(i.rttMs) : i.note || t('ping.timeoutRow') }}
            </td>
          </tr>
        </tbody>
      </table>
    </div>
  </ResultPanel>
</template>
