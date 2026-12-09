<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Input } from '@/components/ui/input'
import { SegmentedButtons, type SegmentOption } from '@/components/ui/segmented'
import Field from '@/components/Field.vue'
import ToolPage from '@/components/ToolPage.vue'
import PingResults from '@/components/results/PingResults.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import type { PingParams } from '@/lib/ipc'
import { useNetStore } from '@/stores/net'
import { intOr } from '@/lib/num'

const { t } = useI18n()
const task = useTask('ping')
const net = useNetStore()

const host = ref('')
const port = ref<number | null>(null)
const opts = reactive({ count: 4, intervalMs: 1000, size: 56, timeoutMs: 2000, mode: 'auto' as PingParams['mode'], tcpPort: 443 })

const modeOptions = computed<SegmentOption<PingParams['mode']>[]>(() => [
  { value: 'auto', label: t('ping.modeAuto') },
  { value: 'icmp', label: t('ping.modeIcmp') },
  { value: 'tcp', label: t('ping.modeTcp') },
])
const canStart = computed(() => host.value.trim().length > 0)
const noIcmp = computed(() => net.info && !net.info.capabilities.icmp)

function start() {
  const h = host.value.trim()
  if (!h) return
  void task.start(h, {
    host: h,
    count: intOr(opts.count, 4, 0),
    intervalMs: intOr(opts.intervalMs, 1000, 100),
    size: intOr(opts.size, 56, 0),
    timeoutMs: intOr(opts.timeoutMs, 2000, 100),
    mode: opts.mode,
    tcpPort: intOr(opts.tcpPort, 443, 1, 65535),
  })
}

useToolQuery('ping', {
  onPrefill(h, p) {
    if (h) host.value = h
    port.value = p
    if (p) opts.tcpPort = p
  },
  onRerun(params) {
    host.value = params.host
    Object.assign(opts, {
      count: params.count,
      intervalMs: params.intervalMs,
      size: params.size,
      timeoutMs: params.timeoutMs,
      mode: params.mode,
      tcpPort: params.tcpPort,
    })
    start()
  },
})

onMounted(() => void net.load())
</script>

<template>
  <ToolPage :task="task" :can-start="canStart" :save-host="task.target || null" :save-port="port" @start="start">
    <template #target>
      <Field :label="t('target.host')" for="ping-host" class="flex-1">
        <Input
          id="ping-host"
          v-model="host"
          class="font-mono"
          :placeholder="t('target.hostPlaceholder')"
          autocapitalize="off"
          autocorrect="off"
          spellcheck="false"
          inputmode="url"
          enterkeyhint="go"
          :disabled="task.running"
        />
      </Field>
    </template>
    <template #advanced>
      <Field :label="t('ping.count')" for="ping-count" :hint="t('ping.countHint')">
        <Input id="ping-count" v-model.number="opts.count" type="number" min="0" inputmode="numeric" class="font-mono" />
      </Field>
      <Field :label="t('ping.interval')" for="ping-interval">
        <Input id="ping-interval" v-model.number="opts.intervalMs" type="number" min="100" step="100" inputmode="numeric" class="font-mono" />
      </Field>
      <Field :label="t('ping.size')" for="ping-size">
        <Input id="ping-size" v-model.number="opts.size" type="number" min="0" max="65500" inputmode="numeric" class="font-mono" />
      </Field>
      <Field :label="t('ping.timeout')" for="ping-timeout">
        <Input id="ping-timeout" v-model.number="opts.timeoutMs" type="number" min="100" step="100" inputmode="numeric" class="font-mono" />
      </Field>
      <Field :label="t('ping.mode')" class="col-span-full medium:col-span-2">
        <SegmentedButtons v-model="opts.mode" :options="modeOptions" :label="t('ping.mode')" :disabled="task.running" class="w-full" />
      </Field>
      <Field :label="t('ping.tcpPort')" for="ping-tcpport">
        <Input
          id="ping-tcpport"
          v-model.number="opts.tcpPort"
          type="number"
          min="1"
          max="65535"
          inputmode="numeric"
          class="font-mono"
          :disabled="opts.mode === 'icmp'"
        />
      </Field>
    </template>
    <template #notice>
      <p v-if="noIcmp" class="flex gap-3 rounded-lg bg-surface-container px-5 py-3 text-sm text-on-surface-variant">{{ t('ping.noIcmp') }}</p>
    </template>
    <PingResults :items="task.items" :summary="task.summary" :running="task.running" />
  </ToolPage>
</template>
