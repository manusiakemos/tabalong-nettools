<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Bookmark } from 'lucide-vue-next'
import { Input } from '@/components/ui/input'
import { Button } from '@/components/ui/button'
import { NativeSelect } from '@/components/ui/native-select'
import Field from '@/components/Field.vue'
import ToolPage from '@/components/ToolPage.vue'
import DnsResults from '@/components/results/DnsResults.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { DNS_RECORD_TYPES } from '@/lib/ipc'
import { isIp } from '@/lib/net'
import { errorMessage } from '@/lib/format'
import { useSettingsStore } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'

const { t } = useI18n()
const task = useTask('dns')
const settings = useSettingsStore()
const ui = useUiStore()

const OTHER = '__other__'
const name = ref('')
const port = ref<number | null>(null)
const types = ref<string[]>(['A', 'AAAA'])
const resolverChoice = ref<string>(settings.values.dnsResolver)
const customIp = ref('')

// Follow the default from settings until the user picks something here.
let touched = false
watch(
  () => settings.values.dnsResolver,
  (v) => {
    if (!touched) resolverChoice.value = v
  },
)
watch(resolverChoice, () => (touched = true))

const presetResolvers = ['system', 'cloudflare', 'google']
const resolverValue = computed(() => (resolverChoice.value === OTHER ? customIp.value.trim() : resolverChoice.value))
const customValid = computed(() => resolverChoice.value !== OTHER || isIp(customIp.value.trim()))
const canStart = computed(() => name.value.trim().length > 0 && types.value.length > 0 && customValid.value)

function toggle(type: string) {
  types.value = types.value.includes(type) ? types.value.filter((x) => x !== type) : [...types.value, type]
}

function start() {
  const n = name.value.trim()
  if (!n || !types.value.length) return
  // Keep the canonical order A, AAAA, CNAME...
  const recordTypes = DNS_RECORD_TYPES.filter((x) => types.value.includes(x))
  void task.start(n, { name: n, recordTypes, resolver: resolverValue.value || 'system' })
}

async function saveResolver() {
  const ip = customIp.value.trim()
  if (!isIp(ip)) return
  try {
    await settings.addCustomResolver(ip)
    resolverChoice.value = ip
    customIp.value = ''
    ui.toast(t('dns.resolverSaved'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

function applyResolver(r: string) {
  if (presetResolvers.includes(r) || settings.values.customResolvers.includes(r)) resolverChoice.value = r
  else {
    resolverChoice.value = OTHER
    customIp.value = r
  }
}

useToolQuery('dns', {
  onPrefill(h, p) {
    if (h) name.value = h
    port.value = p
  },
  onRerun(params) {
    name.value = params.name
    types.value = [...params.recordTypes]
    applyResolver(params.resolver)
    start()
  },
})
</script>

<template>
  <ToolPage :task="task" :can-start="canStart" :save-host="task.target || null" :save-port="port" @start="start">
    <template #target>
      <Field :label="t('target.domain')" for="dns-name" class="flex-1">
        <Input
          id="dns-name"
          v-model="name"
          class="font-mono"
          :placeholder="t('target.domainPlaceholder')"
          autocapitalize="off"
          autocorrect="off"
          spellcheck="false"
          inputmode="url"
          enterkeyhint="go"
          :disabled="task.running"
        />
      </Field>
      <Field :label="t('dns.resolver')" for="dns-resolver" class="sm:w-52">
        <NativeSelect id="dns-resolver" v-model="resolverChoice" :disabled="task.running">
          <option value="system">{{ t('dns.resolverSystem') }}</option>
          <option value="cloudflare">{{ t('dns.resolverCloudflare') }}</option>
          <option value="google">{{ t('dns.resolverGoogle') }}</option>
          <option v-for="r in settings.values.customResolvers" :key="r" :value="r">{{ r }}</option>
          <option :value="OTHER">{{ t('dns.resolverOther') }}</option>
        </NativeSelect>
      </Field>
    </template>
    <template #advanced>
      <div class="col-span-full flex flex-col gap-2">
        <span class="text-sm font-medium text-muted-foreground">{{ t('dns.recordTypes') }}</span>
        <div class="flex flex-wrap gap-2" role="group" :aria-label="t('dns.recordTypes')">
          <button
            v-for="rt in DNS_RECORD_TYPES"
            :key="rt"
            type="button"
            :aria-pressed="types.includes(rt)"
            class="tap rounded-md border px-3 font-mono text-sm transition-colors md:min-h-8 md:min-w-12"
            :class="
              types.includes(rt)
                ? 'border-primary bg-primary text-primary-foreground'
                : 'border-input bg-card text-foreground hover:bg-muted'
            "
            @click="toggle(rt)"
          >
            {{ rt }}
          </button>
        </div>
        <p v-if="!types.length" class="text-xs text-destructive">{{ t('dns.pickType') }}</p>
      </div>
    </template>
    <template #notice>
      <div v-if="resolverChoice === OTHER" class="flex flex-col gap-2 rounded-lg border bg-card p-3 sm:flex-row sm:items-end">
        <Field
          :label="t('dns.customResolver')"
          for="dns-custom"
          class="flex-1"
          :error="customIp && !customValid ? t('settings.resolverInvalid') : null"
        >
          <Input
            id="dns-custom"
            v-model="customIp"
            class="font-mono"
            :placeholder="t('dns.customPlaceholder')"
            inputmode="decimal"
            autocapitalize="off"
            :disabled="task.running"
          />
        </Field>
        <Button type="button" variant="outline" :disabled="!customIp || !customValid" @click="saveResolver">
          <Bookmark />
          {{ t('dns.saveResolver') }}
        </Button>
      </div>
    </template>
    <DnsResults :items="task.items" :summary="task.summary" :running="task.running" />
  </ToolPage>
</template>
