<script setup lang="ts">
import { computed, onMounted, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Input } from '@/components/ui/input'
import Field from '@/components/Field.vue'
import ToolPage from '@/components/ToolPage.vue'
import TracerouteResults from '@/components/results/TracerouteResults.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { useNetStore } from '@/stores/net'
import { intOr } from '@/lib/num'

const { t } = useI18n()
const task = useTask('traceroute')
const net = useNetStore()

const host = ref('')
const port = ref<number | null>(null)
const opts = reactive({ maxHops: 30, timeoutMs: 2000, probes: 3 })
const canStart = computed(() => host.value.trim().length > 0)
const limited = computed(() => net.info && !net.info.capabilities.traceroute)

function start() {
  const h = host.value.trim()
  if (!h) return
  void task.start(h, {
    host: h,
    maxHops: intOr(opts.maxHops, 30, 1, 64),
    timeoutMs: intOr(opts.timeoutMs, 2000, 100),
    probes: intOr(opts.probes, 3, 1, 10),
  })
}

useToolQuery('traceroute', {
  onPrefill(h, p) {
    if (h) host.value = h
    port.value = p
  },
  onRerun(params) {
    host.value = params.host
    Object.assign(opts, { maxHops: params.maxHops, timeoutMs: params.timeoutMs, probes: params.probes })
    start()
  },
})

onMounted(() => void net.load())
</script>

<template>
  <ToolPage :task="task" :can-start="canStart" :save-host="task.target || null" :save-port="port" @start="start">
    <template #target>
      <Field :label="t('target.host')" for="tr-host" class="flex-1">
        <Input
          id="tr-host"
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
      <Field :label="t('traceroute.maxHops')" for="tr-hops">
        <Input id="tr-hops" v-model.number="opts.maxHops" type="number" min="1" max="64" inputmode="numeric" class="font-mono" />
      </Field>
      <Field :label="t('traceroute.timeout')" for="tr-timeout">
        <Input id="tr-timeout" v-model.number="opts.timeoutMs" type="number" min="100" step="100" inputmode="numeric" class="font-mono" />
      </Field>
      <Field :label="t('traceroute.probes')" for="tr-probes">
        <Input id="tr-probes" v-model.number="opts.probes" type="number" min="1" max="10" inputmode="numeric" class="font-mono" />
      </Field>
    </template>
    <template #notice>
      <p v-if="limited" class="flex gap-3 rounded-lg bg-surface-container px-5 py-3 text-sm text-on-surface-variant">{{ t('traceroute.limited') }}</p>
    </template>
    <TracerouteResults :items="task.items" :summary="task.summary" />
  </ToolPage>
</template>
