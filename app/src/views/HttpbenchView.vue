<script setup lang="ts">
import { computed, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Textarea } from '@/components/ui/textarea'
import { Switch } from '@/components/ui/switch'
import { Label } from '@/components/ui/label'
import Field from '@/components/Field.vue'
import ToolPage from '@/components/ToolPage.vue'
import HttpbenchResults from '@/components/results/HttpbenchResults.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { HTTPBENCH_MAX_CONNECTIONS, HTTPBENCH_MAX_DURATION_SEC, HTTPBENCH_METHODS } from '@/lib/ipc'
import { intOr } from '@/lib/num'
import { useUiStore } from '@/stores/ui'

const { t } = useI18n()
const task = useTask('httpbench')
const ui = useUiStore()

const url = ref('')
const port = ref<number | null>(null)
const method = ref('GET')
const opts = reactive({ connections: 8, durationSec: 10, timeoutMs: 5000, headers: '', body: '', insecure: false })

const canStart = computed(() => url.value.trim().length > 0)
const bodyAllowed = computed(() => !['GET', 'HEAD', 'OPTIONS'].includes(method.value))

/** Host part of the URL, for the confirmation text and "save to servers". */
function hostOf(raw: string): string {
  const s = raw.trim()
  try {
    return new URL(s.includes('://') ? s : `http://${s}`).hostname.replace(/^\[|\]$/g, '')
  } catch {
    return s
  }
}

const saveHost = computed(() => (task.target ? hostOf(task.target) : null))

async function start() {
  const u = url.value.trim()
  if (!u) return
  const ok = await ui.confirm({
    title: t('httpbench.confirmTitle', { host: hostOf(u) }),
    description: t('httpbench.confirmBody', { host: hostOf(u) }),
    confirmLabel: t('httpbench.confirmAccept'),
  })
  if (!ok) return
  void task.start(u, {
    url: u,
    method: method.value,
    headers: opts.headers,
    body: bodyAllowed.value ? opts.body : '',
    connections: intOr(opts.connections, 8, 1, HTTPBENCH_MAX_CONNECTIONS),
    durationSec: intOr(opts.durationSec, 10, 1, HTTPBENCH_MAX_DURATION_SEC),
    timeoutMs: intOr(opts.timeoutMs, 5000, 100, 30_000),
    insecure: opts.insecure,
  })
}

useToolQuery('httpbench', {
  onPrefill(h, p) {
    port.value = p
    if (!h) return
    const https = p === 443 || p === 8443
    const showPort = p !== null && p !== (https ? 443 : 80)
    const host = h.includes(':') && !h.startsWith('[') ? `[${h}]` : h
    url.value = `${https ? 'https' : 'http'}://${host}${showPort ? `:${p}` : ''}/`
  },
  onRerun(params) {
    url.value = params.url
    method.value = params.method
    Object.assign(opts, {
      connections: params.connections,
      durationSec: params.durationSec,
      timeoutMs: params.timeoutMs,
      headers: params.headers,
      body: params.body,
      insecure: params.insecure,
    })
    void start()
  },
})
</script>

<template>
  <ToolPage :task="task" :can-start="canStart" :save-host="saveHost" :save-port="port" @start="start">
    <template #target>
      <Field :label="t('httpbench.method')" for="hb-method" class="medium:w-32">
        <NativeSelect id="hb-method" v-model="method" :disabled="task.running">
          <option v-for="m in HTTPBENCH_METHODS" :key="m" :value="m">{{ m }}</option>
        </NativeSelect>
      </Field>
      <Field :label="t('httpbench.url')" for="hb-url" class="flex-1">
        <Input
          id="hb-url"
          v-model="url"
          class="font-mono"
          :placeholder="t('httpbench.urlPlaceholder')"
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
      <Field :label="t('httpbench.connections')" for="hb-conn" :hint="t('httpbench.max', { n: HTTPBENCH_MAX_CONNECTIONS })">
        <Input
          id="hb-conn"
          v-model.number="opts.connections"
          type="number"
          min="1"
          :max="HTTPBENCH_MAX_CONNECTIONS"
          inputmode="numeric"
          class="font-mono"
        />
      </Field>
      <Field :label="t('httpbench.duration')" for="hb-dur" :hint="t('httpbench.max', { n: HTTPBENCH_MAX_DURATION_SEC })">
        <Input
          id="hb-dur"
          v-model.number="opts.durationSec"
          type="number"
          min="1"
          :max="HTTPBENCH_MAX_DURATION_SEC"
          inputmode="numeric"
          class="font-mono"
        />
      </Field>
      <Field :label="t('httpbench.timeout')" for="hb-timeout">
        <Input id="hb-timeout" v-model.number="opts.timeoutMs" type="number" min="100" step="100" inputmode="numeric" class="font-mono" />
      </Field>
      <div class="flex flex-col justify-end gap-1.5 pb-1">
        <div class="flex items-center gap-2">
          <Switch id="hb-insecure" v-model="opts.insecure" />
          <Label for="hb-insecure">{{ t('httpbench.insecure') }}</Label>
        </div>
      </div>
      <Field :label="t('httpbench.headers')" for="hb-headers" :hint="t('httpbench.headersHint')" class="col-span-full">
        <Textarea
          id="hb-headers"
          v-model="opts.headers"
          rows="3"
          class="font-mono text-sm"
          placeholder="Authorization: Bearer ..."
          autocapitalize="off"
          spellcheck="false"
        />
      </Field>
      <Field v-if="bodyAllowed" :label="t('httpbench.body')" for="hb-body" class="col-span-full">
        <Textarea id="hb-body" v-model="opts.body" rows="4" class="font-mono text-sm" autocapitalize="off" spellcheck="false" />
      </Field>
    </template>
    <template #notice>
      <p class="flex gap-3 rounded-lg bg-surface-container px-5 py-3 text-sm text-on-surface-variant">
        {{ t('httpbench.notice', { c: HTTPBENCH_MAX_CONNECTIONS, s: HTTPBENCH_MAX_DURATION_SEC }) }}
      </p>
    </template>
    <HttpbenchResults :items="task.items" :summary="task.summary" :running="task.running" />
  </ToolPage>
</template>
