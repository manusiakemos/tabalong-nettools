<script setup lang="ts">
import { computed, nextTick, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { NativeSelect } from '@/components/ui/native-select'
import { Switch } from '@/components/ui/switch'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import Field from '@/components/Field.vue'
import type { SpeedtestServer } from '@/lib/ipc'
import { errorMessage } from '@/lib/format'
import { IPERF3_PORT, hasCredentials, isHttpUrl, librespeedBase, librespeedUrls, serverHost } from '@/lib/speedtest'
import { useSettingsStore } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'

/**
 * Add / edit a Speed Test server profile. "LibreSpeed" is only a way to fill
 * the three URLs from one base URL; it is saved as a plain `http` profile.
 */
const open = defineModel<boolean>('open', { default: false })
/** null = new; a profile with id '' (from history) is saved as a new one */
const props = defineProps<{ server: SpeedtestServer | null }>()
const emit = defineEmits<{ saved: [server: SpeedtestServer] }>()

const { t } = useI18n()
const settings = useSettingsStore()
const ui = useUiStore()

type ServerType = 'librespeed' | 'http' | 'iperf3'
type FieldName = 'base' | 'downloadUrl' | 'uploadUrl' | 'pingUrl' | 'host' | 'port'

const blank = () => ({
  type: 'librespeed' as ServerType,
  label: '',
  base: '',
  downloadUrl: '',
  uploadUrl: '',
  pingUrl: '',
  insecure: false,
  host: '',
  port: IPERF3_PORT as string | number,
})

const form = reactive(blank())
const errors = reactive<Partial<Record<FieldName, string>>>({})
const saveError = ref<string | null>(null)
const saving = ref(false)

const editing = computed(() => !!props.server?.id)

function clearErrors() {
  for (const k of Object.keys(errors) as FieldName[]) delete errors[k]
  saveError.value = null
}

watch(open, (o) => {
  if (!o) return
  clearErrors()
  const s = props.server
  if (!s) {
    Object.assign(form, blank())
    return
  }
  const base = s.protocol === 'http' ? librespeedBase(s) : null
  Object.assign(form, {
    type: s.protocol === 'iperf3' ? 'iperf3' : base !== null ? 'librespeed' : 'http',
    label: s.label,
    base: base ?? '',
    downloadUrl: s.downloadUrl,
    uploadUrl: s.uploadUrl,
    pingUrl: s.pingUrl,
    insecure: s.insecure,
    host: s.host,
    port: s.port || IPERF3_PORT,
  })
})

function setBase(value: string | number | undefined) {
  form.base = String(value ?? '')
  Object.assign(form, librespeedUrls(form.base))
}

function draft(): SpeedtestServer {
  const iperf = form.type === 'iperf3'
  return {
    id: props.server?.id ?? '',
    label: form.label.trim(),
    protocol: iperf ? 'iperf3' : 'http',
    downloadUrl: iperf ? '' : form.downloadUrl.trim(),
    uploadUrl: iperf ? '' : form.uploadUrl.trim(),
    pingUrl: iperf ? '' : form.pingUrl.trim(),
    insecure: !iperf && form.insecure,
    host: iperf ? form.host.trim().replace(/^\[|\]$/g, '') : '',
    port: iperf ? Number(form.port) : IPERF3_PORT,
  }
}

/** Placeholder of the name field: what is used when it stays empty. */
const derivedName = computed(() => serverHost(draft()) || t('speedtest.dialog.labelPlaceholder'))

function urlError(url: string): string | undefined {
  if (!isHttpUrl(url)) return t('speedtest.dialog.urlInvalid')
  if (hasCredentials(url)) return t('speedtest.dialog.urlCredentials')
}

function validate(s: SpeedtestServer): boolean {
  clearErrors()
  if (s.protocol === 'iperf3') {
    if (!s.host) errors.host = t('speedtest.dialog.hostRequired')
    // no scheme, path, credentials or ":port" (an IPv6 literal has two or more colons)
    else if (/[\s/@?#]/.test(s.host) || /^[^:]*:[^:]*$/.test(s.host)) errors.host = t('speedtest.dialog.hostInvalid')
    if (!Number.isInteger(s.port) || s.port < 1 || s.port > 65535) errors.port = t('servers.portInvalid')
  } else {
    if (form.type === 'librespeed') {
      const base = form.base.trim()
      if (base && urlError(base)) errors.base = urlError(base)
      else if (!base && !s.downloadUrl) errors.base = t('speedtest.dialog.baseRequired')
    }
    if (!s.downloadUrl) errors.downloadUrl = t('speedtest.dialog.downloadRequired')
    else errors.downloadUrl = urlError(s.downloadUrl)
    if (s.uploadUrl) errors.uploadUrl = urlError(s.uploadUrl)
    if (s.pingUrl) errors.pingUrl = urlError(s.pingUrl)
  }
  return !Object.values(errors).some(Boolean)
}

const FIELD_IDS: Record<FieldName, string> = {
  base: 'sts-base',
  downloadUrl: 'sts-download',
  uploadUrl: 'sts-upload',
  pingUrl: 'sts-ping',
  host: 'sts-host',
  port: 'sts-port',
}

async function submit() {
  const server = draft()
  if (!validate(server)) {
    await nextTick()
    const first = (Object.keys(FIELD_IDS) as FieldName[]).find((k) => errors[k])
    if (first) document.getElementById(FIELD_IDS[first])?.focus()
    return
  }
  saving.value = true
  try {
    const saved = await settings.saveSpeedtestServer(server)
    ui.toast(t('speedtest.saved'), 'success')
    emit('saved', saved)
    open.value = false
  } catch (e) {
    saveError.value = errorMessage(e)
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent>
      <DialogHeader>
        <DialogTitle>{{ editing ? t('speedtest.editServer') : t('speedtest.dialog.newTitle') }}</DialogTitle>
        <DialogDescription>{{ t('speedtest.dialog.description') }}</DialogDescription>
      </DialogHeader>
      <form id="speedtest-server-form" class="flex flex-col gap-4" novalidate @submit.prevent="submit">
        <Field :label="t('speedtest.dialog.type')" for="sts-type" :hint="t(`speedtest.dialog.typeHint.${form.type}`)">
          <NativeSelect id="sts-type" v-model="form.type" @change="clearErrors">
            <option value="librespeed">LibreSpeed</option>
            <option value="http">{{ t('speedtest.dialog.typeHttp') }}</option>
            <option value="iperf3">iperf3</option>
          </NativeSelect>
        </Field>
        <Field :label="`${t('speedtest.dialog.label')} (${t('common.optional')})`" for="sts-label">
          <Input id="sts-label" v-model="form.label" :placeholder="derivedName" autocomplete="off" />
        </Field>

        <div v-if="form.type === 'iperf3'" class="grid gap-4 medium:grid-cols-3">
          <Field :label="t('speedtest.host')" for="sts-host" :error="errors.host" class="medium:col-span-2">
            <Input
              id="sts-host"
              v-model="form.host"
              class="font-mono"
              placeholder="192.168.1.10"
              autocapitalize="off"
              autocorrect="off"
              spellcheck="false"
              inputmode="url"
              :aria-invalid="!!errors.host"
            />
          </Field>
          <Field :label="t('target.port')" for="sts-port" :error="errors.port">
            <Input
              id="sts-port"
              v-model="form.port"
              class="font-mono"
              type="number"
              min="1"
              max="65535"
              inputmode="numeric"
              :aria-invalid="!!errors.port"
            />
          </Field>
        </div>

        <template v-else>
          <Field
            v-if="form.type === 'librespeed'"
            :label="t('speedtest.dialog.baseUrl')"
            for="sts-base"
            :error="errors.base"
            :hint="t('speedtest.dialog.baseUrlHint')"
          >
            <Input
              id="sts-base"
              :model-value="form.base"
              class="font-mono"
              placeholder="http://192.168.1.10:8080/"
              autocapitalize="off"
              autocorrect="off"
              spellcheck="false"
              inputmode="url"
              :aria-invalid="!!errors.base"
              @update:model-value="setBase"
            />
          </Field>
          <Field
            :label="t('speedtest.dialog.downloadUrl')"
            for="sts-download"
            :error="errors.downloadUrl"
            :hint="t('speedtest.dialog.downloadHint')"
          >
            <Input
              id="sts-download"
              v-model="form.downloadUrl"
              class="font-mono"
              autocapitalize="off"
              autocorrect="off"
              spellcheck="false"
              inputmode="url"
              :aria-invalid="!!errors.downloadUrl"
            />
          </Field>
          <Field
            :label="`${t('speedtest.dialog.uploadUrl')} (${t('common.optional')})`"
            for="sts-upload"
            :error="errors.uploadUrl"
            :hint="t('speedtest.dialog.uploadHint')"
          >
            <Input
              id="sts-upload"
              v-model="form.uploadUrl"
              class="font-mono"
              autocapitalize="off"
              autocorrect="off"
              spellcheck="false"
              inputmode="url"
              :aria-invalid="!!errors.uploadUrl"
            />
          </Field>
          <Field
            :label="`${t('speedtest.dialog.pingUrl')} (${t('common.optional')})`"
            for="sts-ping"
            :error="errors.pingUrl"
            :hint="t('speedtest.dialog.pingHint')"
          >
            <Input
              id="sts-ping"
              v-model="form.pingUrl"
              class="font-mono"
              autocapitalize="off"
              autocorrect="off"
              spellcheck="false"
              inputmode="url"
              :aria-invalid="!!errors.pingUrl"
            />
          </Field>
          <div class="flex min-h-11 items-center gap-3">
            <Switch id="sts-insecure" v-model="form.insecure" />
            <Label for="sts-insecure">{{ t('speedtest.dialog.insecure') }}</Label>
          </div>
        </template>

        <p v-if="saveError" role="alert" class="px-1 text-sm break-words text-error">{{ saveError }}</p>
      </form>
      <DialogFooter>
        <Button variant="outline" @click="open = false">{{ t('common.cancel') }}</Button>
        <Button type="submit" form="speedtest-server-form" :disabled="saving">{{ t('common.save') }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
