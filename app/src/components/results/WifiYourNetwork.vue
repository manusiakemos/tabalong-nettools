<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import ResultPanel from './ResultPanel.vue'
import WifiSignal from './WifiSignal.vue'
import { Badge, type BadgeVariants } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import type { WifiBand, WifiNetwork, WifiOverlap } from '@/lib/ipc'
import { bandLabel, connectionPlace, seriesColor } from '@/lib/wifi'

/** Everything that sits on the spectrum of the connected network, worst first. */
const props = defineProps<{
  connected: WifiNetwork | null
  /** the device is on Wi-Fi, even when the scan did not list its network */
  linked: boolean
  overlaps: WifiOverlap[]
  networks: WifiNetwork[]
  selectedId: string | null
}>()
/** Band shown on the page; interference only exists on the connected one. */
const band = defineModel<WifiBand>('band', { required: true })
const emit = defineEmits<{ select: [id: string] }>()
const { t } = useI18n()

const onBand = computed(() => props.connected?.band === band.value)

const SHOWN = 6
const showAll = ref(false)
const SEVERITY: Record<WifiOverlap['severity'], BadgeVariants['variant']> = {
  high: 'destructive',
  medium: 'warning',
  low: 'muted',
}

const rows = computed(() => {
  const me = props.connected
  if (!me) return []
  const byId = new Map(props.networks.map((n) => [n.id, n]))
  return props.overlaps.flatMap((o) => {
    const net = byId.get(o.id)
    if (!net) return []
    // Which part of *your* channel the neighbour also uses.
    const span = me.highMhz - me.lowMhz || 1
    const from = Math.max(0, (Math.max(me.lowMhz, net.lowMhz) - me.lowMhz) / span)
    const to = Math.min(1, (Math.min(me.highMhz, net.highMhz) - me.lowMhz) / span)
    return [{ o, net, left: from * 100, width: Math.max(0, to - from) * 100 }]
  })
})
const visible = computed(() => (showAll.value ? rows.value : rows.value.slice(0, SHOWN)))

/** Strong = high or medium, the same count the summary uses. */
const verdict = computed(() => {
  const strong = rows.value.filter((r) => r.o.severity !== 'low')
  const cochannel = strong.filter((r) => r.o.kind === 'cochannel').length
  if (strong.length) {
    return {
      dot: strong.some((r) => r.o.severity === 'high') ? 'bg-accent-red' : 'bg-accent-yellow',
      title: t('wifi.verdictStrong', { n: strong.length }),
      detail: t('wifi.verdictCounts', { co: cochannel, part: strong.length - cochannel }),
    }
  }
  return {
    dot: 'bg-accent-green',
    title: t(rows.value.length ? 'wifi.verdictWeak' : 'wifi.verdictClear'),
    detail: null,
  }
})
</script>

<template>
  <ResultPanel :title="t('wifi.yourTitle')" :count="onBand ? rows.length : undefined">
    <p v-if="!connected" class="px-4 py-4 text-sm text-on-surface-variant">{{ t(linked ? 'wifi.notInScan' : 'wifi.notConnected') }}</p>
    <div v-else-if="!onBand" class="flex flex-col items-start gap-1 px-4 py-3.5 text-sm">
      <p class="font-medium">{{ t('wifi.otherBandTitle', { band: bandLabel(connected.band) }) }}</p>
      <p class="break-words text-on-surface-variant">
        {{
          t('wifi.otherBandBody', {
            name: connected.ssid || t('wifi.hidden'),
            channel: connected.channel,
            shown: bandLabel(band),
          })
        }}
      </p>
      <Button class="mt-2" variant="outline" size="sm" @click="band = connected.band">
        {{ t('wifi.showBand', { band: bandLabel(connected.band) }) }}
      </Button>
    </div>
    <template v-else>
      <div class="flex flex-col gap-2 border-b border-outline-variant px-4 py-3.5">
        <p class="text-xs break-words text-on-surface-variant">
          {{ connected.ssid || t('wifi.hidden') }} ·
          <span class="font-mono tabular">{{ connectionPlace(connected, t).join(' · ') }}</span>
        </p>
        <div class="flex items-start gap-2.5">
          <span class="mt-1.5 size-2 shrink-0 rounded-full" :class="verdict.dot" aria-hidden="true" />
          <div>
            <p class="text-sm font-medium">{{ verdict.title }}</p>
            <p v-if="verdict.detail" class="text-sm text-on-surface-variant">{{ verdict.detail }}</p>
          </div>
        </div>
      </div>

      <template v-if="rows.length">
        <p class="px-4 pt-3 text-xs text-on-surface-variant">{{ t('wifi.trackHint') }}</p>
        <ul>
          <li v-for="r in visible" :key="r.o.id" class="border-b border-outline-variant">
            <button
              type="button"
              class="state-layer flex w-full flex-col gap-1.5 px-4 py-3 text-left"
              :class="selectedId === r.o.id ? 'bg-surface-container-high' : ''"
              :aria-pressed="selectedId === r.o.id"
              @click="emit('select', r.o.id)"
            >
              <span class="flex w-full items-center gap-2">
                <span class="size-2.5 shrink-0 rounded-[3px]" :style="{ background: seriesColor(r.net) }" aria-hidden="true" />
                <span class="min-w-0 flex-1 truncate text-sm font-medium">{{ r.net.ssid || t('wifi.hidden') }}</span>
                <WifiSignal :dbm="r.net.rssiDbm" />
              </span>
              <span class="font-mono text-xs text-on-surface-variant tabular">
                <template v-if="r.net.bssid">{{ r.net.bssid }} · </template>{{ t('wifi.channelN', { n: r.net.channel }) }} ·
                {{ r.net.widthMhz }} MHz
              </span>
              <span class="flex flex-wrap items-center gap-1.5">
                <Badge :variant="SEVERITY[r.o.severity]">{{ t(`wifi.severity.${r.o.severity}`) }}</Badge>
                <Badge variant="outline">{{ t(`wifi.kind.${r.o.kind}`) }}</Badge>
                <Badge v-if="r.o.sameSsid" variant="default">{{ t('wifi.sameSsid') }}</Badge>
                <span class="text-xs text-on-surface-variant tabular">{{ t('wifi.overlapMhz', { n: r.o.overlapMhz }) }}</span>
              </span>
              <span class="relative block h-2.5 w-full overflow-hidden rounded-xs border border-outline" aria-hidden="true">
                <span
                  class="wifi-hatch absolute inset-y-0"
                  :style="{ left: `${r.left}%`, width: `${r.width}%`, color: `var(--wifi-sev-${r.o.severity})` }"
                />
              </span>
            </button>
          </li>
        </ul>
        <div v-if="rows.length > SHOWN" class="border-b border-outline-variant px-4 py-2">
          <Button variant="ghost" size="sm" :aria-expanded="showAll" @click="showAll = !showAll">
            {{ showAll ? t('wifi.showLess') : t('wifi.showAll', { n: rows.length }) }}
          </Button>
        </div>
      </template>

      <dl class="flex flex-col gap-2 px-4 py-3.5 text-sm">
        <div v-for="k in ['cochannel', 'overlap'] as const" :key="k">
          <dt class="font-medium">{{ t(`wifi.kind.${k}`) }}</dt>
          <dd class="text-on-surface-variant">{{ t(`wifi.kindHelp.${k}`) }}</dd>
        </div>
      </dl>
    </template>
  </ResultPanel>
</template>
