<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useMediaQuery } from '@vueuse/core'
import { ArrowDown, ArrowUp } from 'lucide-vue-next'
import ResultPanel from './ResultPanel.vue'
import WifiSignal from './WifiSignal.vue'
import { tbl } from './table'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { NativeSelect } from '@/components/ui/native-select'
import type { WifiNetwork } from '@/lib/ipc'
import { bandLabel, intersects, seriesColor } from '@/lib/wifi'

/** Every network of the latest round: table on wide screens, stacked rows on phones. */
const props = defineProps<{
  networks: WifiNetwork[]
  connectedId: string | null
  selectedId: string | null
}>()
const emit = defineEmits<{ select: [id: string | null]; hover: [id: string | null]; reveal: [] }>()
const { t } = useI18n()
const wide = useMediaQuery('(min-width: 768px)')

type SortKey = 'signal' | 'name' | 'channel' | 'band' | 'security' | 'generation' | 'cochannel' | 'overlapping'
const COLUMNS: { key: SortKey; numeric?: boolean }[] = [
  { key: 'name' },
  { key: 'signal', numeric: true },
  { key: 'channel', numeric: true },
  { key: 'band' },
  { key: 'security' },
  { key: 'generation' },
  { key: 'cochannel', numeric: true },
  { key: 'overlapping', numeric: true },
]
const VALUE: Record<SortKey, (n: WifiNetwork) => string | number> = {
  signal: (n) => n.rssiDbm,
  name: (n) => (n.ssid ?? '').toLowerCase(),
  channel: (n) => n.centerMhz,
  band: (n) => Number(n.band),
  security: (n) => n.security ?? '',
  generation: (n) => n.generation ?? 0,
  cochannel: (n) => n.cochannel,
  overlapping: (n) => n.overlapping,
}
/** Signal, generation and the interference counts read best from high to low. */
const startsDescending = (k: SortKey) => k === 'signal' || k === 'generation' || k === 'cochannel' || k === 'overlapping'

const sortKey = ref<SortKey>('signal')
const descending = ref(true)

function sortBy(key: SortKey) {
  if (key === sortKey.value) descending.value = !descending.value
  else {
    sortKey.value = key
    descending.value = startsDescending(key)
  }
}
const selectKey = computed({
  get: () => sortKey.value,
  set: (k) => {
    sortKey.value = k
    descending.value = startsDescending(k)
  },
})

const sorted = computed(() => {
  const value = VALUE[sortKey.value]
  const dir = descending.value ? -1 : 1
  return [...props.networks].sort((a, b) => {
    const x = value(a)
    const y = value(b)
    return (x < y ? -dir : x > y ? dir : 0) || b.rssiDbm - a.rssiDbm
  })
})

const selected = computed(() => props.networks.find((n) => n.id === props.selectedId) ?? null)
const overlapping = computed(() => {
  const s = selected.value
  return s ? props.networks.filter((n) => intersects(s, n)).sort((a, b) => b.rssiDbm - a.rssiDbm) : []
})
const overlappingIds = computed(() => new Set(overlapping.value.map((n) => n.id)))
/** With a selection, rows it does not touch step back (colour, not opacity: text stays readable). */
const dimmed = (n: WifiNetwork) => !!selected.value && n.id !== selected.value.id && !overlappingIds.value.has(n.id)

const toggle = (id: string) => emit('select', props.selectedId === id ? null : id)
const name = (n: WifiNetwork) => n.ssid || t('wifi.hidden')
const security = (n: WifiNetwork) => (n.security === 'Open' ? t('wifi.open') : (n.security ?? '-'))
const generation = (n: WifiNetwork) => (n.generation ? `Wi-Fi ${n.generation}` : '-')
const selectionText = computed(() =>
  overlapping.value.length ? t('wifi.selectionSome', { n: overlapping.value.length }) : t('wifi.selectionNone'),
)
</script>

<template>
  <ResultPanel :title="t('wifi.listTitle')" :count="networks.length">
    <template #toolbar>
      <label v-if="!wide" class="flex items-center gap-2 text-sm text-on-surface-variant">
        {{ t('wifi.sortBy') }}
        <NativeSelect v-model="selectKey" class="w-40">
          <option v-for="c in COLUMNS" :key="c.key" :value="c.key">{{ t(`wifi.col.${c.key}`) }}</option>
        </NativeSelect>
      </label>
    </template>

    <div v-if="wide" class="max-h-[60vh] overflow-auto">
      <table :class="tbl.table">
        <thead>
          <tr>
            <th
              v-for="c in COLUMNS"
              :key="c.key"
              :class="[tbl.th, '!px-2 first:!pl-4']"
              :aria-sort="sortKey === c.key ? (descending ? 'descending' : 'ascending') : undefined"
            >
              <button
                type="button"
                class="state-layer -mx-2 inline-flex min-h-9 items-center gap-1 rounded-full px-2"
                :class="sortKey === c.key ? 'text-on-surface' : ''"
                @click="sortBy(c.key)"
              >
                {{ t(`wifi.col.${c.key}`) }}
                <component :is="descending ? ArrowDown : ArrowUp" v-if="sortKey === c.key" class="size-3.5" aria-hidden="true" />
              </button>
            </th>
          </tr>
        </thead>
        <tbody>
          <template v-for="n in sorted" :key="n.id">
            <tr
              class="cursor-pointer"
              :class="[tbl.row, n.id === selectedId ? 'bg-surface-container-high' : '', dimmed(n) ? 'text-on-surface-variant' : '']"
              @click="toggle(n.id)"
              @mouseenter="emit('hover', n.id)"
              @mouseleave="emit('hover', null)"
            >
              <td :class="[tbl.td, 'max-w-[16rem] !pr-2 font-sans']">
                <button
                  type="button"
                  class="flex min-h-9 w-full flex-col items-start justify-center text-left"
                  :aria-pressed="n.id === selectedId"
                  @click.stop="toggle(n.id)"
                  @focus="emit('hover', n.id)"
                  @blur="emit('hover', null)"
                >
                  <span class="flex max-w-full items-center gap-2">
                    <span
                      class="size-2.5 shrink-0 rounded-[3px]"
                      :class="dimmed(n) ? 'opacity-30' : ''"
                      :style="{ background: seriesColor(n) }"
                      aria-hidden="true"
                    />
                    <span class="font-medium break-all">{{ name(n) }}</span>
                  </span>
                  <span v-if="n.bssid" class="font-mono text-xs text-on-surface-variant">{{ n.bssid }}</span>
                </button>
                <span class="flex flex-wrap items-center gap-1">
                  <Badge v-if="n.id === connectedId" variant="default">{{ t('wifi.you') }}</Badge>
                  <span v-if="overlappingIds.has(n.id)" class="flex items-center gap-1.5 text-xs text-on-surface-variant">
                    <span class="wifi-hatch h-3 w-4 rounded-xs border border-outline" aria-hidden="true" />
                    {{ t('wifi.overlapsSelected') }}
                  </span>
                  <span v-if="n.missed" class="text-xs text-on-surface-variant">{{ t('wifi.missed', { n: n.missed }) }}</span>
                </span>
              </td>
              <td :class="[tbl.td, '!px-2']"><WifiSignal :dbm="n.rssiDbm" /></td>
              <td :class="[tbl.td, '!px-2 whitespace-nowrap']">
                {{ n.channel }}
                <span class="block text-xs text-on-surface-variant">{{ n.widthMhz }} MHz</span>
              </td>
              <td :class="[tbl.td, '!px-2 whitespace-nowrap']">{{ bandLabel(n.band) }}</td>
              <td :class="[tbl.td, '!px-2']">{{ security(n) }}</td>
              <td :class="[tbl.td, '!px-2 whitespace-nowrap']">{{ generation(n) }}</td>
              <td :class="[tbl.td, '!px-2']">{{ n.cochannel }}</td>
              <td :class="[tbl.td, '!px-2']">{{ n.overlapping }}</td>
            </tr>
          </template>
        </tbody>
      </table>
    </div>

    <ul v-else>
      <li v-for="n in sorted" :key="n.id" class="border-b border-outline-variant last:border-b-0">
        <button
          type="button"
          class="state-layer flex w-full flex-col gap-1.5 px-4 py-3.5 text-left"
          :class="[n.id === selectedId ? 'bg-surface-container-high' : '', dimmed(n) ? 'text-on-surface-variant' : '']"
          :aria-pressed="n.id === selectedId"
          :aria-expanded="n.id === selectedId"
          @click="toggle(n.id)"
        >
          <span class="flex w-full items-center gap-2">
            <span
              class="size-2.5 shrink-0 rounded-[3px]"
              :class="dimmed(n) ? 'opacity-30' : ''"
              :style="{ background: seriesColor(n) }"
              aria-hidden="true"
            />
            <span class="min-w-0 flex-1 truncate text-sm font-medium">{{ name(n) }}</span>
            <WifiSignal :dbm="n.rssiDbm" />
          </span>
          <span v-if="n.bssid" class="font-mono text-xs text-on-surface-variant">{{ n.bssid }}</span>
          <span class="font-mono text-xs text-on-surface-variant tabular">
            {{ t('wifi.channelN', { n: n.channel }) }} · {{ n.widthMhz }} MHz · {{ bandLabel(n.band) }} · {{ security(n) }}
            <template v-if="n.generation"> · {{ generation(n) }}</template>
          </span>
          <span class="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-on-surface-variant">
            <Badge v-if="n.id === connectedId" variant="default">{{ t('wifi.you') }}</Badge>
            <span v-if="overlappingIds.has(n.id)" class="flex items-center gap-1.5">
              <span class="wifi-hatch h-3 w-4 rounded-xs border border-outline" aria-hidden="true" />
              {{ t('wifi.overlapsSelected') }}
            </span>
            <span class="tabular">{{ t('wifi.cochannelN', { n: n.cochannel }) }}</span>
            <span class="tabular">{{ t('wifi.overlappingN', { n: n.overlapping }) }}</span>
            <span v-if="n.missed">{{ t('wifi.missed', { n: n.missed }) }}</span>
          </span>
        </button>
        <div v-if="n.id === selectedId" class="flex flex-col items-start gap-2 bg-surface-container-high px-4 pb-3.5 text-sm">
          <p>{{ selectionText }}</p>
          <ul v-if="overlapping.length" class="flex flex-col gap-1">
            <li v-for="o in overlapping" :key="o.id" class="text-on-surface-variant">
              {{ name(o) }}
              <span class="font-mono text-xs tabular">({{ t('wifi.channelN', { n: o.channel }) }}, {{ o.rssiDbm }} dBm)</span>
            </li>
          </ul>
          <Button variant="outline" size="sm" @click="emit('reveal')">{{ t('wifi.showOnGraph') }}</Button>
        </div>
      </li>
    </ul>
  </ResultPanel>
</template>
