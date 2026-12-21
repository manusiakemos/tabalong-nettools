<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { Activity, ArrowDown, ArrowUp, CircleAlert } from 'lucide-vue-next'
import StatGrid, { type Stat } from '../StatGrid.vue'
import ResultPanel from './ResultPanel.vue'
import type { SpeedtestItem, SpeedtestSummary } from '@/lib/ipc'
import { fmtBytes, fmtDuration, fmtFigure, fmtMbps, fmtMs } from '@/lib/format'
import { meanMbps, type PingProbe, type ThroughputItem, type ThroughputPhase } from '@/lib/speedtest'

const props = defineProps<{ items: SpeedtestItem[]; summary: SpeedtestSummary | null; running?: boolean }>()
const { t } = useI18n()

const PHASES: ThroughputPhase[] = ['download', 'upload']
/** shown for a figure that was not measured */
const NONE = '—'

const probes = computed(() => props.items.filter((i): i is PingProbe => i.phase === 'ping'))
const samples = computed(() => {
  const of = (phase: ThroughputPhase) => props.items.filter((i): i is ThroughputItem => i.phase === phase)
  return { download: of('download'), upload: of('upload') }
})
/** Phase being measured right now, taken from the newest item. */
const livePhase = computed(() => (props.running ? (props.items[props.items.length - 1]?.phase ?? null) : null))

interface Figure {
  key: 'ping' | ThroughputPhase
  label: string
  value: string
  unit: string
  note: string
  error: string | null
  active: boolean
}

const figure = (v: number | null | undefined) => (v === null || v === undefined ? NONE : fmtFigure(v))
const jitterNote = (v: number | null) => (v === null ? '' : t('speedtest.jitter', { v: fmtMs(v) }))

const pingFigure = computed<Figure>(() => {
  const base = { key: 'ping' as const, label: t('speedtest.ping'), unit: 'ms', error: null, active: livePhase.value === 'ping' }
  const s = props.summary
  if (s) {
    if (!s.ping) return { ...base, value: NONE, note: t('speedtest.notRun') }
    return {
      ...base,
      value: figure(s.ping.avgMs),
      note: jitterNote(s.ping.jitterMs),
      error: s.ping.received === 0 ? t('speedtest.noReply') : null,
    }
  }
  const rtts = probes.value.map((p) => p.rttMs).filter((v): v is number => v !== null)
  if (!rtts.length) {
    const failed = probes.value.length > 0 && livePhase.value !== 'ping'
    const connecting = props.running && !props.items.length
    return { ...base, value: NONE, note: connecting ? t('speedtest.connecting') : '', error: failed ? t('speedtest.noReply') : null }
  }
  let diff = 0
  for (let i = 1; i < rtts.length; i++) diff += Math.abs(rtts[i] - rtts[i - 1])
  return {
    ...base,
    value: fmtFigure(rtts.reduce((a, b) => a + b, 0) / rtts.length),
    note: jitterNote(rtts.length > 1 ? diff / (rtts.length - 1) : null),
  }
})

function phaseFigure(phase: ThroughputPhase): Figure {
  const base = { key: phase, label: t(`speedtest.${phase}`), unit: 'Mbps', error: null, active: livePhase.value === phase }
  const moved = (bytes: number) => t('speedtest.transferred', { v: fmtBytes(bytes) })
  if (props.summary) {
    const p = props.summary[phase]
    if (!p) return { ...base, value: NONE, note: t('speedtest.notRun') }
    return { ...base, value: figure(p.mbps), note: moved(p.bytes), error: p.error }
  }
  const list = samples.value[phase]
  if (!list.length) return { ...base, value: NONE, note: '' }
  const last = list[list.length - 1]
  // The running phase shows the newest sample, a finished one its average.
  const mbps = base.active ? last.mbps : meanMbps(list)
  return { ...base, value: figure(mbps), note: base.active && last.warmup ? t('speedtest.warmingUp') : moved(last.bytes) }
}

const visible = computed(() => !!props.running || !!props.summary || props.items.length > 0)
const figures = computed<Figure[]>(() => [pingFigure.value, ...PHASES.map(phaseFigure)])
const ICONS = { ping: Activity, download: ArrowDown, upload: ArrowUp }

/** Mbps over time per direction (viewBox 0..100 x 0..40); warm-up is dashed. */
const charts = computed(() =>
  PHASES.flatMap((phase) => {
    const list = samples.value[phase]
    if (list.length < 2) return []
    const peak = Math.max(...list.map((p) => p.mbps), 1)
    const end = list[list.length - 1].t || 1
    const x = (p: ThroughputItem) => ((p.t / end) * 100).toFixed(2)
    const point = (p: ThroughputItem) => `${x(p)},${(38 - (p.mbps / peak) * 34).toFixed(2)}`
    const firstCounted = list.findIndex((p) => !p.warmup)
    // The dashed line runs up to the first counted sample so the two join.
    const warm = firstCounted < 0 ? list : list.slice(0, firstCounted + 1)
    const counted = list.filter((p) => !p.warmup)
    const line = counted.map(point).join(' ')
    const title = t(phase === 'download' ? 'speedtest.chartDownload' : 'speedtest.chartUpload')
    return [
      {
        phase,
        title,
        peak,
        end,
        label: t('speedtest.chartAria', { title, peak: fmtMbps(peak) }),
        warm: warm.length > 1 && list.some((p) => p.warmup) ? warm.map(point).join(' ') : '',
        line: counted.length > 1 ? line : '',
        area: counted.length > 1 ? `${x(counted[0])},40 ${line} ${x(counted[counted.length - 1])},40` : '',
      },
    ]
  }),
)

const details = computed<Stat[]>(() => {
  const s = props.summary
  if (!s) return []
  const stats: Stat[] = [
    { label: t('speedtest.server'), value: s.server || '-' },
    { label: t('speedtest.protocol'), value: s.protocol === 'http' ? 'HTTP' : 'iperf3' },
    { label: t('speedtest.host'), value: s.host || '-' },
    { label: t('speedtest.ip'), value: s.ip || '-', ip: s.ip || null },
  ]
  if (s.ping) {
    const { sent, received } = s.ping
    stats.push(
      { label: t('speedtest.pingMethod'), value: s.ping.method.toUpperCase() },
      {
        label: t('speedtest.replies'),
        value: `${received}/${sent}`,
        tone: received === sent ? 'good' : received === 0 ? 'bad' : 'warn',
      },
    )
  }
  stats.push({ label: t('speedtest.dataUsed'), value: fmtBytes(s.bytesTotal) })
  const streams = s.download?.streams ?? s.upload?.streams
  if (streams !== undefined) stats.push({ label: t('speedtest.streams'), value: String(streams) })
  for (const phase of PHASES) {
    const p = s[phase]
    if (!p) continue
    const name = t(`speedtest.${phase}`)
    stats.push({ label: t('speedtest.phaseDuration', { phase: name }), value: fmtDuration(p.durationMs) })
    if (p.retransmits !== null && p.retransmits !== undefined) {
      stats.push({ label: t('speedtest.retransmits', { phase: name }), value: String(p.retransmits) })
    }
  }
  return stats
})
</script>

<template>
  <section v-if="visible" :aria-label="t('speedtest.results')" class="overflow-hidden rounded-lg bg-surface-container">
    <dl class="grid grid-cols-1 divide-y divide-outline-variant medium:grid-cols-3 medium:divide-x medium:divide-y-0">
      <div
        v-for="f in figures"
        :key="f.key"
        class="flex min-w-0 flex-col gap-2 px-6 py-5 transition-colors duration-300 ease-out-quint"
        :class="f.active ? 'bg-surface-container-high' : ''"
      >
        <dt class="flex items-center gap-2 text-sm text-on-surface-variant">
          <component :is="ICONS[f.key]" class="size-4 shrink-0" aria-hidden="true" />
          <span class="font-medium">{{ f.label }}</span>
          <span v-if="f.active" class="ml-auto text-xs text-on-surface">{{ t('speedtest.measuring') }}</span>
        </dt>
        <dd class="flex items-baseline gap-2">
          <span class="truncate font-mono text-5xl leading-tight tabular select-text">{{ f.value }}</span>
          <span class="text-sm text-on-surface-variant">{{ f.unit }}</span>
        </dd>
        <dd class="min-h-4 text-xs text-on-surface-variant tabular">{{ f.note }}</dd>
        <dd v-if="f.error" class="flex items-start gap-1.5 text-xs text-error">
          <CircleAlert class="mt-px size-3.5 shrink-0" aria-hidden="true" />
          <span class="min-w-0 break-words select-text">{{ f.error }}</span>
        </dd>
      </div>
    </dl>
    <p class="sr-only" role="status">
      {{ livePhase ? t('speedtest.measuringPhase', { phase: t(`speedtest.${livePhase}`) }) : '' }}
    </p>
  </section>

  <div v-if="charts.length" class="grid gap-4" :class="charts.length > 1 ? 'expanded:grid-cols-2' : ''">
    <ResultPanel v-for="c in charts" :key="c.phase" :title="c.title">
      <div class="px-4 py-3">
        <div class="mb-1 flex justify-between gap-3 font-mono text-xs text-on-surface-variant tabular">
          <span>Mbps</span>
          <span>{{ t('speedtest.peak', { v: fmtMbps(c.peak) }) }}</span>
        </div>
        <svg viewBox="0 0 100 40" preserveAspectRatio="none" class="h-32 w-full text-primary" role="img" :aria-label="c.label">
          <polygon v-if="c.area" :points="c.area" fill="currentColor" fill-opacity="0.12" />
          <polyline
            v-if="c.warm"
            :points="c.warm"
            fill="none"
            stroke="currentColor"
            stroke-opacity="0.5"
            stroke-width="1.5"
            stroke-dasharray="4 4"
            vector-effect="non-scaling-stroke"
          />
          <polyline
            v-if="c.line"
            :points="c.line"
            fill="none"
            stroke="currentColor"
            stroke-width="1.5"
            vector-effect="non-scaling-stroke"
          />
        </svg>
        <div class="mt-1 flex justify-between font-mono text-xs text-on-surface-variant tabular">
          <span>0 s</span>
          <span>{{ c.end.toFixed(1) }} s</span>
        </div>
        <p v-if="c.warm" class="mt-1 text-xs text-on-surface-variant">{{ t('speedtest.warmupNote') }}</p>
      </div>
    </ResultPanel>
  </div>

  <StatGrid v-if="details.length" :stats="details" :title="t('task.summary')" />
</template>
