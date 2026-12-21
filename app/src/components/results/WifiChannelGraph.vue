<script setup lang="ts">
import { computed, nextTick, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useElementSize } from '@vueuse/core'
import type { WifiBand, WifiNetwork } from '@/lib/ipc'
import { AXIS_CHANNELS, BAND_SPAN, DFS_RANGE, bandLabel, channelFreq, intersects, seriesColor } from '@/lib/wifi'

/**
 * One band as frequency (x) against signal (y). Every network is a hill over
 * the spectrum it occupies; hatching marks what it shares with the focused
 * network (the hovered or selected one, otherwise the connected one).
 */
const props = defineProps<{
  /** networks of `band` only */
  networks: WifiNetwork[]
  band: WifiBand
  connectedId: string | null
  /** hovered or selected network: highlighted, the ones it does not touch are dimmed */
  focusId: string | null
  selectedId: string | null
}>()
const emit = defineEmits<{ select: [id: string | null]; hover: [id: string | null] }>()
const { t } = useI18n()
const uid = useId()

/** Minimum pixels per MHz; wider bands scroll sideways on small screens. */
const PX_PER_MHZ: Record<WifiBand, number> = { '2.4': 0, '5': 1.2, '6': 1 }
const PAD = 6
const TOP = 30
const BOTTOM = 30
const Y_MIN = -100

const scroller = ref<HTMLElement | null>(null)
const { width: viewWidth } = useElementSize(scroller)

const domain = computed(() => {
  let [lo, hi] = BAND_SPAN[props.band]
  for (const n of props.networks) {
    lo = Math.min(lo, n.lowMhz - 2)
    hi = Math.max(hi, n.highMhz + 2)
  }
  return { lo, hi, span: hi - lo }
})
const yMax = computed(() =>
  Math.max(-20, Math.ceil((Math.max(Y_MIN, ...props.networks.map((n) => n.rssiDbm)) + 6) / 10) * 10),
)
const height = computed(() => (viewWidth.value && viewWidth.value < 520 ? 260 : 330))
const width = computed(
  () => Math.max(Math.floor(viewWidth.value), Math.ceil(domain.value.span * PX_PER_MHZ[props.band])) || 320,
)
const overflowing = computed(() => viewWidth.value > 0 && width.value > viewWidth.value + 1)
const baseY = computed(() => height.value - BOTTOM)
const pxPerMhz = computed(() => (width.value - PAD * 2) / domain.value.span)

const xOf = (mhz: number) => PAD + (mhz - domain.value.lo) * pxPerMhz.value
const yOf = (dbm: number) =>
  TOP + ((yMax.value - Math.min(yMax.value, Math.max(Y_MIN, dbm))) / (yMax.value - Y_MIN)) * (baseY.value - TOP)

/** Trapezoid over the occupied spectrum with slightly slanted sides. */
function shape(n: WifiNetwork): string {
  const slant = Math.min(4, n.widthMhz * 0.15)
  // Keep the weakest signals visible as a low bump.
  const top = yOf(Math.max(n.rssiDbm, Y_MIN + 3))
  return [
    [xOf(n.lowMhz), baseY.value],
    [xOf(n.lowMhz + slant), top],
    [xOf(n.highMhz - slant), top],
    [xOf(n.highMhz), baseY.value],
  ]
    .map(([x, y]) => `${x.toFixed(1)},${y.toFixed(1)}`)
    .join(' ')
}

const focus = computed(() => props.networks.find((n) => n.id === props.focusId) ?? null)
const highlighted = computed(() => {
  const f = focus.value
  return f ? new Set([f.id, ...props.networks.filter((n) => intersects(f, n)).map((n) => n.id)]) : null
})

/** Hatched intersections with the focused (or connected) network. */
const zone = computed(() => {
  const base = focus.value ?? props.networks.find((n) => n.id === props.connectedId)
  if (!base) return null
  const others = props.networks.filter((n) => n.missed === 0 && intersects(base, n))
  return others.length ? { base: shape(base), others: others.map((n) => ({ id: n.id, points: shape(n) })) } : null
})

const hills = computed(() => {
  const rank = (n: WifiNetwork) => (n.id === props.focusId ? 2 : n.id === props.connectedId ? 1 : 0)
  // Back to front: strongest first so weaker hills stay visible inside them.
  return [...props.networks]
    .sort((a, b) => rank(a) - rank(b) || b.rssiDbm - a.rssiDbm)
    .map((n) => {
      const dim = !!highlighted.value && !highlighted.value.has(n.id)
      const isFocus = n.id === props.focusId
      const missed = n.missed > 0
      return {
        id: n.id,
        points: shape(n),
        color: seriesColor(n),
        connected: n.id === props.connectedId,
        dim,
        missed,
        fill: dim ? 0.03 : missed ? 0.05 : isFocus ? 0.3 : 0.14,
        stroke: dim ? 0.18 : missed ? 0.55 : 1,
        strokeWidth: isFocus ? 2.5 : 1.5,
      }
    })
})

/** Names near the peaks: focused and connected always, then the strongest that fit. */
const labels = computed(() => {
  const w = width.value
  const priority = (n: WifiNetwork) => (n.id === props.focusId ? 2 : n.id === props.connectedId ? 1 : 0)
  const candidates = props.networks
    .filter((n) => !highlighted.value || highlighted.value.has(n.id))
    .sort((a, b) => priority(b) - priority(a) || b.rssiDbm - a.rssiDbm)
  const limit = Math.max(4, Math.floor(w / 90))
  const boxes: { x1: number; x2: number; y: number }[] = []
  const out: { id: string; text: string; x: number; y: number; color: string; strong: boolean }[] = []
  for (const n of candidates) {
    const must = priority(n) > 0
    if (!must && out.length >= limit) break
    let text = n.ssid || (n.bssid ? n.bssid.slice(-5) : `${t('wifi.channelShort')} ${n.channel}`)
    if (text.length > 18) text = `${text.slice(0, 17)}…`
    if (n.id === props.connectedId) text = `${text} (${t('wifi.you')})`
    const half = text.length * 3.4 + 4
    const x = Math.min(w - half, Math.max(half, xOf(n.centerMhz)))
    const peak = yOf(n.rssiDbm)
    const free = [peak - 7, peak - 22, peak + 16, peak - 37].find(
      (y) =>
        y >= 12 && y <= baseY.value - 4 && !boxes.some((b) => x - half < b.x2 && x + half > b.x1 && Math.abs(y - b.y) < 14),
    )
    if (free === undefined && !must) continue
    const y = free ?? Math.max(12, peak - 7)
    boxes.push({ x1: x - half, x2: x + half, y })
    out.push({ id: n.id, text, x, y, color: seriesColor(n), strong: must })
  }
  return out
})

const gridLines = computed(() => [-90, -70, -50, -30, -10].filter((v) => v < yMax.value))

const axis = computed(() => {
  const all = AXIS_CHANNELS[props.band]
  let shown: number[]
  if (props.band === '2.4') shown = 5 * pxPerMhz.value >= 18 ? all : all.filter((c) => c % 2 === 1)
  else if (props.band === '5') shown = 20 * pxPerMhz.value >= 26 ? all : all.filter((_, i) => i % 2 === 0)
  else {
    const every = Math.max(1, Math.ceil(34 / (20 * pxPerMhz.value)))
    shown = all.filter((_, i) => i % every === 0)
  }
  return shown.map((channel) => ({
    channel,
    x: xOf(channelFreq(props.band, channel)),
    // 1, 6 and 11 are the 2.4 GHz channels that do not overlap each other.
    major: props.band === '2.4' && (channel === 1 || channel === 6 || channel === 11),
  }))
})

const dfs = computed(() => (props.band === '5' ? { x: xOf(DFS_RANGE[0]), w: xOf(DFS_RANGE[1]) - xOf(DFS_RANGE[0]) } : null))
const hasMissed = computed(() => props.networks.some((n) => n.missed > 0))
const hasConnected = computed(() => props.networks.some((n) => n.id === props.connectedId))

// ---------- pointer and keyboard ----------

/** Networks whose hill covers the pointer, smallest first, so stacked hills stay reachable. */
function under(e: MouseEvent): string[] {
  const rect = (e.currentTarget as SVGElement).getBoundingClientRect()
  const mhz = domain.value.lo + (e.clientX - rect.left - PAD) / pxPerMhz.value
  const dbm = yMax.value - ((e.clientY - rect.top - TOP) / (baseY.value - TOP)) * (yMax.value - Y_MIN)
  return props.networks
    .filter((n) => mhz >= n.lowMhz && mhz <= n.highMhz && n.rssiDbm >= dbm - 5)
    .sort((a, b) => a.rssiDbm - b.rssiDbm)
    .map((n) => n.id)
}

function onClick(e: MouseEvent) {
  const label = (e.target as Element).closest('[data-network]')
  if (label) return emit('select', label.getAttribute('data-network'))
  const ids = under(e)
  if (!ids.length) return emit('select', null)
  // Tapping the same spot again walks through the stacked networks.
  const at = ids.indexOf(props.selectedId ?? '')
  if (at === -1) emit('select', ids[0])
  else emit('select', ids.length === 1 ? null : ids[(at + 1) % ids.length])
}

function onMove(e: PointerEvent) {
  if (e.pointerType !== 'mouse') return
  const ids = under(e)
  const selected = props.selectedId
  emit('hover', selected && ids.includes(selected) ? selected : (ids[0] ?? null))
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') return emit('select', null)
  const dir = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0
  if (!dir) return
  e.preventDefault()
  const order = [...props.networks].sort((a, b) => a.centerMhz - b.centerMhz || b.rssiDbm - a.rssiDbm)
  if (!order.length) return
  const at = order.findIndex((n) => n.id === props.selectedId)
  const next = at === -1 ? (dir === 1 ? 0 : order.length - 1) : (at + dir + order.length) % order.length
  emit('select', order[next].id)
}

/** Scrolls the focused network into view when it is completely outside it. */
function reveal(center: boolean) {
  const el = scroller.value
  if (!el) return
  const n =
    props.networks.find((x) => x.id === props.selectedId) ??
    (center
      ? (props.networks.find((x) => x.id === props.connectedId) ??
        [...props.networks].sort((a, b) => b.rssiDbm - a.rssiDbm)[0])
      : undefined)
  if (!n) return
  const hidden = xOf(n.highMhz) < el.scrollLeft + 16 || xOf(n.lowMhz) > el.scrollLeft + el.clientWidth - 16
  if (center || hidden) el.scrollLeft = xOf(n.centerMhz) - el.clientWidth / 2
}
watch([() => props.band, () => viewWidth.value > 0], () => void nextTick(() => reveal(true)))
watch(
  () => props.selectedId,
  () => void nextTick(() => reveal(false)),
)
</script>

<template>
  <div class="flex flex-col gap-2 px-2 pt-2 pb-3">
    <div class="flex">
      <!-- Signal scale stays put while the plot scrolls. -->
      <svg :width="38" :height="height" class="shrink-0 font-mono text-[11px] text-on-surface-variant" aria-hidden="true">
        <text x="32" y="12" text-anchor="end" fill="currentColor">dBm</text>
        <text v-for="v in gridLines" :key="v" x="32" :y="yOf(v) + 4" text-anchor="end" fill="currentColor">{{ v }}</text>
        <text x="32" :y="height - 10" text-anchor="end" fill="currentColor">{{ t('wifi.channelShort') }}</text>
      </svg>

      <div
        ref="scroller"
        class="min-w-0 flex-1 overflow-x-auto rounded-sm"
        tabindex="0"
        role="group"
        :aria-label="t('wifi.graphLabel', { band: bandLabel(band), n: networks.length })"
        @keydown="onKey"
      >
        <svg
          :width="width"
          :height="height"
          class="block cursor-pointer font-mono text-[11px] text-on-surface-variant select-none"
          role="img"
          :aria-label="t('wifi.graphLabel', { band: bandLabel(band), n: networks.length })"
          @click="onClick"
          @pointermove="onMove"
          @pointerleave="emit('hover', null)"
        >
          <defs>
            <pattern :id="`${uid}-hatch`" patternUnits="userSpaceOnUse" width="6" height="6" patternTransform="rotate(45)">
              <line x1="1" y1="0" x2="1" y2="6" stroke="var(--on-surface)" stroke-width="2" stroke-opacity="0.45" />
            </pattern>
            <clipPath v-if="zone" :id="`${uid}-clip`">
              <polygon :points="zone.base" />
            </clipPath>
          </defs>

          <g v-if="dfs">
            <rect :x="dfs.x" :y="0" :width="dfs.w" :height="baseY" fill="var(--surface-container)" />
            <text :x="dfs.x + 6" y="12" fill="currentColor">DFS</text>
          </g>
          <line v-for="v in gridLines" :key="v" x1="0" :x2="width" :y1="yOf(v)" :y2="yOf(v)" stroke="var(--outline)" stroke-dasharray="2 4" />

          <g>
            <polygon
              v-for="h in hills"
              :key="h.id"
              :points="h.points"
              :fill="h.color"
              :fill-opacity="h.fill"
              :stroke="h.color"
              :stroke-opacity="h.stroke"
              :stroke-width="h.strokeWidth"
              :stroke-dasharray="h.missed ? '5 4' : undefined"
              stroke-linejoin="round"
              class="transition-[fill-opacity,stroke-opacity] duration-150"
            />
          </g>
          <g v-if="zone" :clip-path="`url(#${uid}-clip)`" class="pointer-events-none">
            <polygon v-for="o in zone.others" :key="o.id" :points="o.points" :fill="`url(#${uid}-hatch)`" />
          </g>
          <!-- Your network: a heavy outline in the text colour, on top of the hatching. -->
          <template v-for="h in hills" :key="h.id">
            <polyline
              v-if="h.connected"
              :points="h.points"
              fill="none"
              stroke="var(--on-surface)"
              stroke-width="3.5"
              :stroke-opacity="h.dim ? 0.35 : 1"
              :stroke-dasharray="h.missed ? '6 4' : undefined"
              stroke-linejoin="round"
              class="pointer-events-none"
            />
          </template>

          <line x1="0" :x2="width" :y1="baseY" :y2="baseY" stroke="var(--on-surface-variant)" stroke-opacity="0.6" />
          <g v-for="a in axis" :key="a.channel">
            <line :x1="a.x" :x2="a.x" :y1="baseY" :y2="baseY + 4" stroke="var(--on-surface-variant)" stroke-opacity="0.6" />
            <text
              :x="a.x"
              :y="height - 10"
              text-anchor="middle"
              :fill="a.major ? 'var(--on-surface)' : 'currentColor'"
              :font-weight="a.major ? 700 : 400"
            >
              {{ a.channel }}
            </text>
          </g>

          <text
            v-for="l in labels"
            :key="l.id"
            :data-network="l.id"
            :x="l.x"
            :y="l.y"
            text-anchor="middle"
            :fill="l.color"
            :font-weight="l.strong ? 700 : 500"
            stroke="var(--surface)"
            stroke-width="3.5"
            stroke-linejoin="round"
            paint-order="stroke"
            class="font-sans text-xs"
          >
            {{ l.text }}
          </text>
        </svg>
      </div>
    </div>

    <ul class="flex flex-wrap gap-x-4 gap-y-1 px-2 text-xs text-on-surface-variant">
      <li v-if="zone" class="flex items-center gap-1.5">
        <span class="wifi-hatch h-3 w-5 rounded-xs border border-outline" aria-hidden="true" />
        {{ t('wifi.legendHatch') }}
      </li>
      <li v-if="hasConnected" class="flex items-center gap-1.5">
        <span class="h-3 w-5 rounded-xs border-[3px] border-on-surface" aria-hidden="true" />
        {{ t('wifi.legendYou') }}
      </li>
      <li v-if="hasMissed" class="flex items-center gap-1.5">
        <span class="h-3 w-5 rounded-xs border border-dashed border-on-surface-variant" aria-hidden="true" />
        {{ t('wifi.legendMissed') }}
      </li>
      <li v-if="band === '5'" class="flex items-center gap-1.5">
        <span class="h-3 w-5 rounded-xs border border-outline bg-surface-container" aria-hidden="true" />
        {{ t('wifi.legendDfs') }}
      </li>
    </ul>
    <p v-if="overflowing" class="px-2 text-xs text-on-surface-variant">{{ t('wifi.scrollHint') }}</p>
  </div>
</template>
