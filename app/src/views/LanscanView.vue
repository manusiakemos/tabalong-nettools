<script setup lang="ts">
import { computed, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Switch } from '@/components/ui/switch'
import { Label } from '@/components/ui/label'
import Field from '@/components/Field.vue'
import ToolPage from '@/components/ToolPage.vue'
import LanscanResults from '@/components/results/LanscanResults.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { intOr } from '@/lib/num'
import { isCidr } from '@/lib/net'
import { useNetStore } from '@/stores/net'
import { useSettingsStore } from '@/stores/settings'

const { t } = useI18n()
const task = useTask('lanscan')
const net = useNetStore()
const settings = useSettingsStore()

const cidr = ref('')
const detecting = ref(false)
const opts = reactive({ timeoutMs: 800, concurrency: settings.values.lanscanConcurrency, mdns: true })
let concurrencyTouched = false
watch(
  () => settings.values.lanscanConcurrency,
  (v) => {
    if (!concurrencyTouched) opts.concurrency = v
  },
)

const interfaces = computed(() => (net.info?.interfaces ?? []).filter((i) => !i.ip.startsWith('127.') && i.ip !== '::1'))
const ipv4Ifaces = computed(() => interfaces.value.filter((i) => i.ip.includes('.')))
const autoCidr = computed(() => (ipv4Ifaces.value[0] ?? interfaces.value[0])?.cidr ?? '')
const noArp = computed(() => net.info && !net.info.capabilities.arp)
const cidrValid = computed(() => !cidr.value.trim() || isCidr(cidr.value.trim()))

onMounted(async () => {
  detecting.value = true
  await net.load(true)
  detecting.value = false
  if (!cidr.value && autoCidr.value) cidr.value = autoCidr.value
})

function start() {
  if (!cidrValid.value) return
  const c = cidr.value.trim()
  void task.start(c || autoCidr.value || 'auto', {
    cidr: c || undefined,
    timeoutMs: intOr(opts.timeoutMs, 800, 50),
    concurrency: intOr(opts.concurrency, settings.values.lanscanConcurrency, 1, 50),
    mdns: opts.mdns,
  })
}

useToolQuery('lanscan', {
  // From the subnet calculator; the user still starts the scan.
  onPrefill(_host, _port, extra) {
    if (extra.cidr && isCidr(extra.cidr)) cidr.value = extra.cidr
  },
  onRerun(params) {
    cidr.value = params.cidr ?? ''
    opts.timeoutMs = params.timeoutMs
    opts.concurrency = params.concurrency
    concurrencyTouched = true
    opts.mdns = params.mdns
    start()
  },
})
</script>

<template>
  <ToolPage :task="task" :can-start="cidrValid" @start="start">
    <template #target>
      <Field
        :label="t('lanscan.cidr')"
        for="lan-cidr"
        class="flex-1"
        :hint="detecting ? t('lanscan.detecting') : t('lanscan.cidrHint')"
        :error="cidrValid ? null : t('lanscan.cidrInvalid')"
      >
        <Input
          id="lan-cidr"
          v-model="cidr"
          class="font-mono"
          :placeholder="autoCidr || '192.168.1.0/24'"
          autocapitalize="off"
          autocorrect="off"
          spellcheck="false"
          inputmode="url"
          :disabled="task.running"
        />
      </Field>
      <Field v-if="interfaces.length > 1" :label="t('lanscan.interface')" for="lan-if" class="medium:w-56">
        <NativeSelect id="lan-if" v-model="cidr" :disabled="task.running">
          <option v-for="i in interfaces" :key="i.name + i.cidr" :value="i.cidr">{{ i.name }} - {{ i.cidr }}</option>
        </NativeSelect>
      </Field>
    </template>
    <template #advanced>
      <Field :label="t('lanscan.timeout')" for="lan-timeout">
        <Input id="lan-timeout" v-model.number="opts.timeoutMs" type="number" min="50" step="50" inputmode="numeric" class="font-mono" />
      </Field>
      <Field :label="t('lanscan.concurrency')" for="lan-conc">
        <Input
          id="lan-conc"
          v-model.number="opts.concurrency"
          type="number"
          min="1"
          max="50"
          inputmode="numeric"
          class="font-mono"
          @input="concurrencyTouched = true"
        />
      </Field>
      <div class="flex min-h-11 items-center gap-3 self-end">
        <Switch id="lan-mdns" v-model="opts.mdns" />
        <Label for="lan-mdns">{{ t('lanscan.mdns') }}</Label>
      </div>
    </template>
    <template #notice>
      <p v-if="noArp" class="flex gap-3 rounded-lg bg-surface-container px-5 py-3 text-sm text-on-surface-variant">{{ t('lanscan.noMac') }}</p>
    </template>
    <LanscanResults :items="task.items" :summary="task.summary" :running="task.running" :status="task.status" />
  </ToolPage>
</template>
