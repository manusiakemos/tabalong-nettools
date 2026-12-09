<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import StatGrid, { type Stat } from '../StatGrid.vue'
import ResultPanel from './ResultPanel.vue'
import { tbl } from './table'
import type { HttpbenchItem, HttpbenchSummary } from '@/lib/ipc'
import { fmtBytes, fmtDuration, fmtMs, fmtRate } from '@/lib/format'

const props = defineProps<{ items: HttpbenchItem[]; summary: HttpbenchSummary | null; running?: boolean }>()
const { t } = useI18n()

/** Live numbers from the per-second samples until the final summary arrives. */
const stats = computed<Stat[]>(() => {
  const s = props.summary
  if (s) {
    const lat = s.latency
    const errTone = s.errors.total === 0 ? 'good' : s.errors.total < s.requests * 0.01 ? 'warn' : 'bad'
    return [
      { label: t('httpbench.requests'), value: s.requests.toLocaleString('en-US') },
      { label: t('httpbench.rps'), value: fmtRate(s.rps) },
      { label: t('httpbench.transfer'), value: `${fmtBytes(s.bytesPerSec)}/s` },
      { label: t('httpbench.avg'), value: fmtMs(lat?.avgMs) },
      { label: t('httpbench.stdev'), value: fmtMs(lat?.stdevMs) },
      { label: t('httpbench.maxLatency'), value: fmtMs(lat?.maxMs) },
      { label: t('httpbench.errors'), value: String(s.errors.total), tone: errTone },
      { label: t('httpbench.non2xx'), value: String(s.non2xx), tone: s.non2xx ? 'warn' : 'default' },
      { label: t('httpbench.connections'), value: String(s.connections) },
      { label: t('httpbench.elapsed'), value: fmtDuration(s.durationMs) },
      { label: t('httpbench.ip'), value: s.ip, ip: s.ip },
    ]
  }
  if (!props.items.length) return []
  const requests = props.items.reduce((a, i) => a + i.requests, 0)
  const errors = props.items.reduce((a, i) => a + i.errors, 0)
  const last = props.items[props.items.length - 1]
  return [
    { label: t('httpbench.requests'), value: requests.toLocaleString('en-US') },
    { label: t('httpbench.rpsNow'), value: fmtRate(last.rps) },
    { label: t('httpbench.p50'), value: fmtMs(last.p50Ms) },
    { label: t('httpbench.p99'), value: fmtMs(last.p99Ms) },
    { label: t('httpbench.errors'), value: String(errors), tone: errors ? 'warn' : 'default' },
  ]
})

const percentiles = computed(() => {
  const lat = props.summary?.latency
  if (!lat) return []
  return [
    ['50%', lat.p50Ms],
    ['75%', lat.p75Ms],
    ['90%', lat.p90Ms],
    ['99%', lat.p99Ms],
  ] as const
})

const errorRows = computed(() => {
  const e = props.summary?.errors
  if (!e || e.total === 0) return []
  return [
    [t('httpbench.errConnect'), e.connect],
    [t('httpbench.errTimeout'), e.timeout],
    [t('httpbench.errRead'), e.read],
  ].filter(([, n]) => (n as number) > 0) as [string, number][]
})

/** Requests/s per second as an SVG polyline (viewBox 0..100 x 0..40). */
const chart = computed(() => {
  const pts = props.items
  if (pts.length < 2) return null
  const max = Math.max(...pts.map((p) => p.rps), 1)
  const step = 100 / (pts.length - 1)
  const line = pts.map((p, i) => `${(i * step).toFixed(2)},${(38 - (p.rps / max) * 34).toFixed(2)}`).join(' ')
  return { line, area: `0,40 ${line} 100,40`, max }
})
</script>

<template>
  <StatGrid v-if="stats.length" :stats="stats" :title="t('task.summary')" />

  <ResultPanel v-if="chart" :title="t('httpbench.chart')">
    <div class="px-4 py-3">
      <div class="mb-1 flex justify-between font-mono text-xs text-on-surface-variant tabular">
        <span>{{ t('httpbench.rps') }}</span>
        <span>{{ t('httpbench.peak') }} {{ fmtRate(chart.max) }}</span>
      </div>
      <svg viewBox="0 0 100 40" preserveAspectRatio="none" class="h-32 w-full text-primary" role="img" :aria-label="t('httpbench.chart')">
        <polygon :points="chart.area" fill="currentColor" fill-opacity="0.12" />
        <polyline :points="chart.line" fill="none" stroke="currentColor" stroke-width="1.5" vector-effect="non-scaling-stroke" />
      </svg>
    </div>
  </ResultPanel>

  <div v-if="summary && (percentiles.length || summary.statusCodes.length || errorRows.length)" class="grid gap-4 expanded:grid-cols-2">
    <ResultPanel v-if="percentiles.length" :title="t('httpbench.distribution')">
      <table :class="tbl.table">
        <tbody>
          <tr v-for="[p, v] in percentiles" :key="p" :class="tbl.row">
            <td :class="tbl.td" class="text-on-surface-variant">{{ p }}</td>
            <td :class="tbl.td" class="text-right">{{ fmtMs(v, 2) }}</td>
          </tr>
        </tbody>
      </table>
    </ResultPanel>
    <ResultPanel v-if="summary.statusCodes.length || errorRows.length" :title="t('httpbench.responses')">
      <table :class="tbl.table">
        <tbody>
          <tr v-for="s in summary.statusCodes" :key="s.code" :class="tbl.row">
            <td :class="[tbl.td, s.code >= 400 ? 'text-destructive' : '']">HTTP {{ s.code }}</td>
            <td :class="tbl.td" class="text-right">{{ s.count.toLocaleString('en-US') }}</td>
          </tr>
          <tr v-for="[label, n] in errorRows" :key="label" :class="tbl.row">
            <td :class="tbl.td" class="font-sans text-destructive">{{ label }}</td>
            <td :class="tbl.td" class="text-right">{{ n.toLocaleString('en-US') }}</td>
          </tr>
        </tbody>
      </table>
    </ResultPanel>
  </div>

  <ResultPanel v-if="items.length" :title="t('httpbench.timeline')" :count="items.length">
    <div class="max-h-[40vh] overflow-auto">
      <table :class="tbl.table">
        <thead>
          <tr>
            <th :class="tbl.th">{{ t('httpbench.second') }}</th>
            <th :class="tbl.th" class="text-right">{{ t('httpbench.rps') }}</th>
            <th :class="tbl.th" class="text-right">p50</th>
            <th :class="tbl.th" class="text-right">p99</th>
            <th :class="tbl.th" class="text-right">{{ t('httpbench.errors') }}</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="i in items" :key="i.t" :class="tbl.row">
            <td :class="tbl.td" class="text-on-surface-variant">{{ i.t.toFixed(1) }} s</td>
            <td :class="tbl.td" class="text-right">{{ fmtRate(i.rps) }}</td>
            <td :class="tbl.td" class="text-right">{{ fmtMs(i.p50Ms) }}</td>
            <td :class="tbl.td" class="text-right">{{ fmtMs(i.p99Ms) }}</td>
            <td :class="[tbl.td, i.errors ? 'text-destructive' : '']" class="text-right">{{ i.errors }}</td>
          </tr>
        </tbody>
      </table>
    </div>
  </ResultPanel>
</template>
