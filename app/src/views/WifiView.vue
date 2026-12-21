<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Wifi } from 'lucide-vue-next'
import { NativeSelect } from '@/components/ui/native-select'
import { SegmentedButtons, type SegmentOption } from '@/components/ui/segmented'
import EmptyState from '@/components/EmptyState.vue'
import Field from '@/components/Field.vue'
import ToolPage from '@/components/ToolPage.vue'
import WifiNotice from '@/components/results/WifiNotice.vue'
import WifiResults from '@/components/results/WifiResults.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { currentPlatform } from '@/lib/platform'
import { useNetStore } from '@/stores/net'

const { t } = useI18n()
const task = useTask('wifi')
const net = useNetStore()

const os = currentPlatform()
// Android allows four scans in two minutes, so its shortest interval is 30 s.
const android = os ? os === 'android' : /Android/i.test(navigator.userAgent)
const intervals = android ? [30, 60, 120] : [5, 10, 30, 60]

type Mode = 'once' | 'monitor'
const mode = ref<Mode>('once')
const intervalSec = ref(android ? 30 : 10)
const modes = computed<SegmentOption<Mode>[]>(() => [
  { value: 'once', label: t('wifi.modeOnce') },
  { value: 'monitor', label: t('wifi.modeMonitor') },
])
const unsupported = computed(() => net.info?.capabilities.wifi === false)

function start() {
  if (unsupported.value) return
  void task.start('Wi-Fi', { count: mode.value === 'monitor' ? 0 : 1, intervalSec: Number(intervalSec.value) })
}

useToolQuery('wifi', {
  onPrefill() {},
  onRerun(params) {
    mode.value = params.count === 0 ? 'monitor' : 'once'
    intervalSec.value = intervals.find((s) => s >= params.intervalSec) ?? intervals[intervals.length - 1]
    start()
  },
})

onMounted(() => void net.load())
</script>

<template>
  <ToolPage
    :task="task"
    :can-start="!unsupported"
    :start-label="mode === 'monitor' ? t('wifi.startMonitor') : t('wifi.scan')"
    @start="start"
  >
    <template #target>
      <Field :label="t('wifi.mode')" class="medium:w-64">
        <SegmentedButtons v-model="mode" :options="modes" :label="t('wifi.mode')" :disabled="task.running" class="w-full" />
      </Field>
      <Field v-if="mode === 'monitor'" :label="t('wifi.interval')" for="wifi-interval" class="medium:w-44">
        <NativeSelect id="wifi-interval" v-model="intervalSec" :disabled="task.running">
          <option v-for="s in intervals" :key="s" :value="s">{{ t('wifi.seconds', { n: s }) }}</option>
        </NativeSelect>
      </Field>
    </template>
    <template v-if="android && mode === 'monitor'" #options>
      <p class="text-xs text-on-surface-variant">{{ t('wifi.androidLimit') }}</p>
    </template>
    <template #notice>
      <p v-if="unsupported" class="flex gap-3 rounded-lg bg-surface-container px-5 py-3 text-sm text-on-surface-variant">
        {{ t('wifi.unsupported') }}
      </p>
    </template>
    <template #task-notice>
      <WifiNotice :status="task.status" :error="task.error" :logs="task.logs" />
    </template>

    <div v-if="!task.items.length && !task.running && !task.status" class="rounded-lg bg-surface-container">
      <EmptyState :icon="Wifi" :title="t('wifi.idleTitle')" :hint="t('wifi.idleHint')" />
    </div>
    <WifiResults
      v-else
      :items="task.items"
      :running="task.running"
      :monitor-sec="task.params?.count === 0 ? task.params.intervalSec : null"
    />
  </ToolPage>
</template>
