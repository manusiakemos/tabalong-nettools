<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Switch } from '@/components/ui/switch'
import { Label } from '@/components/ui/label'
import Field from '@/components/Field.vue'
import ToolPage from '@/components/ToolPage.vue'
import PortscanResults from '@/components/results/PortscanResults.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { PORT_PRESETS } from '@/lib/ipc'
import { intOr } from '@/lib/num'
import { useSettingsStore } from '@/stores/settings'

const { t } = useI18n()
const task = useTask('portscan')
const settings = useSettingsStore()

const host = ref('')
const port = ref<number | null>(null)
const preset = ref<string>('web')
const custom = ref('')
const opts = reactive({ timeoutMs: 1500, concurrency: settings.values.portscanConcurrency, grabBanner: true })

let concurrencyTouched = false
watch(
  () => settings.values.portscanConcurrency,
  (v) => {
    if (!concurrencyTouched) opts.concurrency = v
  },
)

const PORT_LIST = /^\s*\d{1,5}(\s*-\s*\d{1,5})?(\s*,\s*\d{1,5}(\s*-\s*\d{1,5})?)*\s*$/
const customValid = computed(() => preset.value !== 'custom' || PORT_LIST.test(custom.value))
const canStart = computed(() => host.value.trim().length > 0 && customValid.value)

function start() {
  const h = host.value.trim()
  if (!h || !customValid.value) return
  void task.start(h, {
    host: h,
    ports: preset.value === 'custom' ? custom.value.replace(/\s+/g, '') : preset.value,
    timeoutMs: intOr(opts.timeoutMs, 1500, 100),
    concurrency: intOr(opts.concurrency, settings.values.portscanConcurrency, 1, 2000),
    grabBanner: opts.grabBanner,
  })
}

useToolQuery('portscan', {
  onPrefill(h, p) {
    if (h) host.value = h
    port.value = p
    if (p) {
      preset.value = 'custom'
      custom.value = String(p)
    }
  },
  onRerun(params) {
    host.value = params.host
    if ((PORT_PRESETS as readonly string[]).includes(params.ports)) preset.value = params.ports
    else {
      preset.value = 'custom'
      custom.value = params.ports
    }
    opts.timeoutMs = params.timeoutMs
    opts.concurrency = params.concurrency
    concurrencyTouched = true
    opts.grabBanner = params.grabBanner
    start()
  },
})
</script>

<template>
  <ToolPage :task="task" :can-start="canStart" :save-host="task.target || null" :save-port="port" @start="start">
    <template #target>
      <Field :label="t('target.host')" for="ps-host" class="flex-1">
        <Input
          id="ps-host"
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
      <Field :label="t('portscan.preset')" for="ps-preset" class="sm:w-56">
        <NativeSelect id="ps-preset" v-model="preset" :disabled="task.running">
          <option v-for="p in PORT_PRESETS" :key="p" :value="p">{{ t(`portscan.presets.${p}`) }}</option>
          <option value="custom">{{ t('portscan.presets.custom') }}</option>
        </NativeSelect>
      </Field>
    </template>
    <template #advanced>
      <Field :label="t('portscan.timeout')" for="ps-timeout">
        <Input id="ps-timeout" v-model.number="opts.timeoutMs" type="number" min="100" step="100" inputmode="numeric" class="font-mono" />
      </Field>
      <Field :label="t('portscan.concurrency')" for="ps-conc">
        <Input
          id="ps-conc"
          v-model.number="opts.concurrency"
          type="number"
          min="1"
          max="2000"
          inputmode="numeric"
          class="font-mono"
          @input="concurrencyTouched = true"
        />
      </Field>
      <div class="flex items-center gap-3 self-end pb-2">
        <Switch id="ps-banner" v-model="opts.grabBanner" />
        <Label for="ps-banner">{{ t('portscan.grabBanner') }}</Label>
      </div>
    </template>
    <template #notice>
      <div v-if="preset === 'custom'" class="rounded-lg border bg-card p-3">
        <Field
          :label="t('portscan.customPorts')"
          for="ps-custom"
          :error="custom && !customValid ? t('portscan.customRequired') : null"
        >
          <Input
            id="ps-custom"
            v-model="custom"
            class="font-mono"
            :placeholder="t('portscan.customPlaceholder')"
            inputmode="numeric"
            :disabled="task.running"
          />
        </Field>
      </div>
    </template>
    <PortscanResults :items="task.items" :summary="task.summary" :running="task.running" />
  </ToolPage>
</template>
