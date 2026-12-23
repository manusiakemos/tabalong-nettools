<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { LoaderCircle, Wifi, X } from 'lucide-vue-next'
import ResultPanel from './ResultPanel.vue'
import WifiChannelGraph from './WifiChannelGraph.vue'
import WifiChannelRatings from './WifiChannelRatings.vue'
import WifiConnection from './WifiConnection.vue'
import WifiNetworkList from './WifiNetworkList.vue'
import WifiYourNetwork from './WifiYourNetwork.vue'
import EmptyState from '../EmptyState.vue'
import { Button } from '@/components/ui/button'
import { SegmentedButtons } from '@/components/ui/segmented'
import { wifiOpenSettings, type WifiBand, type WifiItem } from '@/lib/ipc'
import { errorMessage, fmtDateTime } from '@/lib/format'
import { WIFI_BANDS, bandLabel, connectedNetwork, connectionOf, overlappingWith } from '@/lib/wifi'
import { useUiStore } from '@/stores/ui'

/** Shows the latest scan round; earlier rounds are not kept. */
const props = defineProps<{ items: WifiItem[]; running?: boolean; monitorSec?: number | null }>()
const { t } = useI18n()
const ui = useUiStore()

const latest = computed(() => props.items[props.items.length - 1] ?? null)
const networks = computed(() => latest.value?.networks ?? [])
const connected = computed(() => connectedNetwork(latest.value))
const connection = computed(() => (latest.value ? connectionOf(latest.value) : null))
const overlaps = computed(() => latest.value?.analysis?.overlaps ?? [])

const bands = computed(() => WIFI_BANDS.filter((b) => networks.value.some((n) => n.band === b)))
const bandChoice = ref<WifiBand | null>(null)
/** The user's pick, else the connected network's band, else the busiest one. */
const band = computed<WifiBand>({
  get: () => {
    if (bandChoice.value && bands.value.includes(bandChoice.value)) return bandChoice.value
    if (connected.value) return connected.value.band
    const count = (b: WifiBand) => networks.value.filter((n) => n.band === b).length
    return [...bands.value].sort((a, b) => count(b) - count(a))[0] ?? '2.4'
  },
  set: (b) => {
    bandChoice.value = b
    if (selected.value && selected.value.band !== b) selectedId.value = null
  },
})
const bandOptions = computed(() => bands.value.map((b) => ({ value: b, label: bandLabel(b) })))
const inBand = computed(() => networks.value.filter((n) => n.band === band.value))

const selectedId = ref<string | null>(null)
const hoverId = ref<string | null>(null)
const selected = computed(() => networks.value.find((n) => n.id === selectedId.value) ?? null)
const focusId = computed(() => hoverId.value ?? selectedId.value)

function select(id: string | null) {
  selectedId.value = id
  hoverId.value = null
  const n = networks.value.find((x) => x.id === id)
  if (n) band.value = n.band
}

const selectedOverlaps = computed(() => {
  const s = selected.value
  return s ? overlappingWith(s, networks.value) : []
})
const name = (ssid: string | null) => ssid || t('wifi.hidden')

const graphPanel = ref<HTMLElement | null>(null)
const revealGraph = () => graphPanel.value?.scrollIntoView({ block: 'start' })

const ratingsPanel = ref<HTMLElement | null>(null)
const listPanel = ref<HTMLElement | null>(null)
/** The interference panel changes height with the band; keep what was tapped below it in place. */
async function keepInPlace(el: HTMLElement | null, change: () => void) {
  const top = el?.getBoundingClientRect().top ?? 0
  change()
  await nextTick()
  if (el) el.closest('main')?.scrollBy({ top: el.getBoundingClientRect().top - top, behavior: 'instant' })
}
const setBandFromRatings = (b: WifiBand) => keepInPlace(ratingsPanel.value, () => (band.value = b))
const selectFromList = (id: string | null) => keepInPlace(listPanel.value, () => select(id))

async function openLocationSettings() {
  try {
    await wifiOpenSettings('location')
  } catch (e) {
    ui.toast(`${t('wifi.openSettingsFailed')}: ${errorMessage(e)}`, 'error')
  }
}
</script>

<template>
  <div v-if="!latest && running" role="status" class="flex flex-col items-center gap-3 rounded-lg bg-surface-container px-6 py-14">
    <LoaderCircle class="size-6 animate-spin" aria-hidden="true" />
    <p class="text-sm text-on-surface-variant">{{ t('wifi.scanning') }}</p>
  </div>

  <template v-else-if="latest">
    <div v-if="latest.namesHidden" role="note" class="flex flex-col items-start gap-2 rounded-lg bg-surface-container px-6 py-4 text-sm">
      <p class="font-medium">{{ t('wifi.namesHiddenTitle') }}</p>
      <p class="text-on-surface-variant">{{ t('wifi.namesHiddenBody') }}</p>
      <Button size="sm" variant="outline" @click="openLocationSettings">{{ t('wifi.openSettings') }}</Button>
    </div>
    <!-- Above the stale note: the signal of the link is live even when the scan is not. -->
    <WifiConnection v-if="connection" :connection="connection" :has-overlaps="overlaps.length > 0" />
    <p v-if="latest.stale" role="note" class="flex items-start gap-3 rounded-md bg-surface-container px-5 py-3 text-sm text-on-surface-variant">
      <span class="mt-1.5 size-2 shrink-0 rounded-full bg-accent-yellow" aria-hidden="true" />
      {{ t('wifi.stale') }}
    </p>

    <div v-if="!networks.length" class="rounded-lg bg-surface-container">
      <EmptyState :icon="Wifi" :title="t('wifi.noNetworks')" :hint="t('wifi.noNetworksHint')" />
    </div>

    <template v-else>
      <div ref="graphPanel" class="scroll-mt-4">
        <ResultPanel :title="t('wifi.graphTitle')">
          <template #toolbar>
            <SegmentedButtons v-if="bands.length > 1" v-model="band" :options="bandOptions" :label="t('wifi.band')" />
          </template>

          <p class="flex flex-wrap gap-x-3 px-4 pt-3 font-mono text-xs text-on-surface-variant tabular">
            <span>{{ t('wifi.round', { n: latest.round }) }}</span>
            <span v-if="latest.at">{{ fmtDateTime(latest.at) }}</span>
            <span v-if="running && monitorSec">{{ t('wifi.everyN', { n: monitorSec }) }}</span>
          </p>

          <WifiChannelGraph
            :networks="inBand"
            :band="band"
            :connected-id="connected?.id ?? null"
            :focus-id="focusId"
            :selected-id="selectedId"
            @select="select"
            @hover="hoverId = $event"
          />

          <!-- What the tapped network collides with, next to the graph for phones. -->
          <div class="border-t border-outline-variant px-4 py-3 text-sm" aria-live="polite">
            <div v-if="selected" class="flex items-start gap-3">
              <div class="min-w-0 flex-1">
                <p class="font-medium break-words">
                  {{ name(selected.ssid) }}
                  <span class="font-mono text-xs font-normal text-on-surface-variant tabular">
                    {{ t('wifi.channelN', { n: selected.channel }) }} · {{ selected.widthMhz }} MHz · {{ selected.rssiDbm }} dBm
                  </span>
                </p>
                <p class="text-on-surface-variant">
                  <template v-if="selectedOverlaps.length">
                    {{ t('wifi.selectionSome', { n: selectedOverlaps.length }) }}
                    {{ selectedOverlaps.map((n) => `${name(n.ssid)} (${n.rssiDbm})`).join(', ') }}
                  </template>
                  <template v-else>{{ t('wifi.selectionNone') }}</template>
                </p>
              </div>
              <Button variant="ghost" size="icon-sm" :aria-label="t('wifi.clearSelection')" @click="select(null)">
                <X aria-hidden="true" />
              </Button>
            </div>
            <p v-else class="text-on-surface-variant">{{ t('wifi.tapHint') }}</p>
          </div>
        </ResultPanel>
      </div>

      <div class="grid grid-cols-1 items-start gap-4 expanded:grid-cols-2">
        <WifiYourNetwork
          v-model:band="band"
          :connected="connected"
          :linked="connection !== null"
          :overlaps="overlaps"
          :networks="networks"
          :selected-id="selectedId"
          @select="select"
        />
        <div ref="ratingsPanel">
          <WifiChannelRatings
            :band="band"
            :channels="latest.analysis?.channels ?? []"
            :connected="connected"
            :band-options="bandOptions"
            @update:band="setBandFromRatings"
          />
        </div>
      </div>

      <div ref="listPanel">
        <WifiNetworkList
          :networks="networks"
          :connected-id="connected?.id ?? null"
          :selected-id="selectedId"
          @select="selectFromList"
          @hover="hoverId = $event"
          @reveal="revealGraph"
        />
      </div>
    </template>
  </template>
</template>
