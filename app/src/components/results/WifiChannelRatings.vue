<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import ResultPanel from './ResultPanel.vue'
import { Badge } from '@/components/ui/badge'
import { SegmentedButtons } from '@/components/ui/segmented'
import type { WifiBand, WifiChannelRating, WifiNetwork } from '@/lib/ipc'
import { WIFI_BANDS, adviceLines, bandLabel, blockLabel, channelAdvice } from '@/lib/wifi'

/** How crowded each candidate channel is, and which one the router should use. */
const props = defineProps<{
  channels: WifiChannelRating[]
  connected: WifiNetwork | null
  /** band shown in the graph; this panel follows it */
  band: WifiBand
}>()
const { t } = useI18n()

const bands = computed(() => WIFI_BANDS.filter((b) => props.channels.some((c) => c.band === b)))
const choice = ref<WifiBand>(props.band)
watch(
  () => props.band,
  (b) => (choice.value = b),
)
const shownBand = computed({
  get: () => (bands.value.includes(choice.value) ? choice.value : bands.value[0]),
  set: (b) => (choice.value = b),
})
const options = computed(() => bands.value.map((b) => ({ value: b, label: bandLabel(b) })))
const rows = computed(() => props.channels.filter((c) => c.band === shownBand.value))
const advice = computed(() => adviceLines(channelAdvice(props.channels, props.connected), t))

/** -95 dBm and below is as good as empty, -30 dBm fills the bar. */
const barWidth = (load: number) => `${Math.min(100, Math.max(5, ((load + 95) / 65) * 100))}%`
const barColor = (r: WifiChannelRating) =>
  r.best ? 'bg-accent-green' : r.current ? 'bg-on-surface' : 'bg-on-surface-variant/70'
</script>

<template>
  <ResultPanel v-if="channels.length" :title="t('wifi.ratingsTitle')">
    <template #toolbar>
      <SegmentedButtons v-if="bands.length > 1" v-model="shownBand" :options="options" :label="t('wifi.band')" />
    </template>

    <div v-if="advice.length" class="flex flex-col gap-1 border-b border-outline-variant px-4 py-3.5">
      <p class="text-base font-medium">{{ advice[0] }}</p>
      <p v-for="line in advice.slice(1)" :key="line" class="text-sm text-on-surface-variant">{{ line }}</p>
    </div>

    <ul>
      <li
        v-for="r in rows"
        :key="`${r.band}-${r.channel}`"
        class="grid grid-cols-[4.5rem_minmax(0,1fr)_3.5rem] items-center gap-3 border-b border-outline-variant px-4 py-2.5"
        :class="r.current ? 'bg-surface-container' : ''"
      >
        <span class="font-mono text-[0.84375rem] font-medium tabular">
          <span class="sr-only">{{ t('wifi.channelShort') }} </span>{{ blockLabel(r) }}
        </span>
        <div class="flex min-w-0 flex-col gap-1.5">
          <div class="flex items-center gap-2">
            <template v-if="r.loadDbm !== null">
              <span class="h-2 min-w-0 flex-1 overflow-hidden rounded-full bg-on-surface/10" aria-hidden="true">
                <span class="block h-full rounded-full" :class="barColor(r)" :style="{ width: barWidth(r.loadDbm) }" />
              </span>
              <span class="shrink-0 font-mono text-xs text-on-surface-variant tabular">{{ Math.round(r.loadDbm) }} dBm</span>
            </template>
            <span v-else class="text-sm text-on-surface-variant">{{ t('wifi.free') }}</span>
          </div>
          <div v-if="r.current || r.best || r.bestDfs || r.dfs" class="flex flex-wrap gap-1">
            <Badge v-if="r.current" variant="default">{{ t('wifi.current') }}</Badge>
            <Badge v-if="r.best" variant="success">{{ t('wifi.best') }}</Badge>
            <Badge v-if="r.bestDfs" variant="info">{{ t('wifi.bestDfs') }}</Badge>
            <Badge v-if="r.dfs" variant="outline">DFS</Badge>
          </div>
        </div>
        <span class="text-right font-mono text-xs text-on-surface-variant tabular">{{ t('wifi.aps', { n: r.aps }) }}</span>
      </li>
    </ul>
    <p class="px-4 py-3 text-xs text-on-surface-variant">{{ t('wifi.ratingHelp') }}</p>
  </ResultPanel>
</template>
