<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ResultPanel from './ResultPanel.vue'
import WifiSignal from './WifiSignal.vue'
import type { WifiConnection, WifiQuality } from '@/lib/ipc'
import { connectionPlace, connectionVerdict } from '@/lib/wifi'

/** The link this device uses now and how good it is; the same on every band tab. */
const props = defineProps<{ connection: WifiConnection; hasOverlaps: boolean }>()
const { t } = useI18n()

const DOT: Record<WifiQuality, string> = {
  excellent: 'bg-accent-green',
  good: 'bg-accent-green',
  fair: 'bg-accent-yellow',
  poor: 'bg-accent-red',
}
const place = computed(() => connectionPlace(props.connection, t).join(' · '))
const verdict = computed(() => connectionVerdict(props.connection, props.hasOverlaps, t))
</script>

<template>
  <ResultPanel :title="t('wifi.connectionTitle')">
    <div class="flex flex-col gap-1 px-4 py-3.5">
      <div class="flex flex-wrap items-center justify-between gap-x-3 gap-y-1">
        <p class="min-w-0 text-md font-medium break-all">{{ connection.ssid || t('wifi.hidden') }}</p>
        <WifiSignal v-if="connection.rssiDbm !== null" :dbm="connection.rssiDbm" />
      </div>
      <p v-if="place" class="font-mono text-xs text-on-surface-variant tabular">{{ place }}</p>
      <p v-if="connection.bssid" class="font-mono text-xs text-on-surface-variant">{{ connection.bssid }}</p>

      <div v-if="verdict && connection.quality" class="mt-2 flex items-start gap-2.5">
        <span class="mt-1.5 size-2 shrink-0 rounded-full" :class="DOT[connection.quality]" aria-hidden="true" />
        <div>
          <p class="text-sm font-medium">{{ verdict.title }}</p>
          <p class="text-sm text-on-surface-variant">{{ verdict.detail }}</p>
          <p class="mt-1 text-xs text-on-surface-variant">{{ t('wifi.connectionHelp') }}</p>
        </div>
      </div>
      <p v-else-if="connection.rssiDbm === null" class="mt-2 text-sm text-on-surface-variant">{{ t('wifi.signalUnknown') }}</p>
    </div>
  </ResultPanel>
</template>
