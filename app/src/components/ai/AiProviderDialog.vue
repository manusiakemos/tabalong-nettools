<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { CircleCheck, ListRestart, LoaderCircle } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Checkbox } from '@/components/ui/checkbox'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { NativeSelect } from '@/components/ui/native-select'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import Field from '@/components/Field.vue'
import { aiModels, type AiKind, type AiProvider } from '@/lib/ipc'
import { errorMessage } from '@/lib/format'
import { AI_PRESETS, PLAIN_HTTP_REFUSED, hostOf, originOf, plainHttpHost, useAiStore } from '@/stores/ai'
import { useUiStore } from '@/stores/ui'

/**
 * Add / edit an AI provider. The API key goes to the OS keychain through the
 * backend and is never shown again; leaving it empty keeps the stored key.
 */
const open = defineModel<boolean>('open', { default: false })
const props = defineProps<{ provider: AiProvider | null }>()

const { t } = useI18n()
const ai = useAiStore()
const ui = useUiStore()

const form = reactive({
  preset: 'openai',
  label: '',
  kind: 'openai' as AiKind,
  baseUrl: '',
  model: '',
  key: '',
  /** host:port the "allow http" box was ticked for; another address needs a new tick */
  allowHttpHost: '',
})
const models = ref<string[]>([])
const error = ref<string | null>(null)
const saving = ref(false)
const loadingModels = ref(false)
/** provider id the key was saved under during this dialog (model list before the first save) */
let draftId = ''
/** origin the draft was last saved with */
let savedOrigin = ''

const editing = computed(() => !!props.provider?.id)
const preset = computed(() => AI_PRESETS.find((p) => p.id === form.preset) ?? AI_PRESETS[AI_PRESETS.length - 1])
/** A stored key only counts for the address it was saved for. */
const keyStored = computed(
  () => editing.value && !!ai.hasKey[props.provider!.id] && originOf(props.provider!.baseUrl) === originOf(form.baseUrl),
)
const keyRequired = computed(() => form.kind !== 'openai' || preset.value.keyRequired)
const allowHttp = computed({
  get: () => !!form.allowHttpHost && form.allowHttpHost === hostOf(form.baseUrl),
  set: (v: boolean) => (form.allowHttpHost = v ? hostOf(form.baseUrl) : ''),
})
/** host the backend refused plain http for (a host name that resolved to a non-local address) */
const refusedHost = ref('')
/** Shown for non-local IP literals; for host names only once ticked or refused. */
const showAllowHttp = computed(() => {
  const h = plainHttpHost(form.baseUrl)
  return h === 'remote' || (h === 'name' && (allowHttp.value || refusedHost.value === hostOf(form.baseUrl)))
})

watch(open, (o) => {
  if (!o) {
    form.key = ''
    return
  }
  const p = props.provider
  draftId = p?.id ?? ''
  savedOrigin = p ? originOf(p.baseUrl) : ''
  models.value = []
  error.value = null
  refusedHost.value = ''
  if (p) {
    const match = AI_PRESETS.find((x) => x.kind === p.kind && x.baseUrl === p.baseUrl)
    Object.assign(form, {
      preset: match?.id ?? 'custom',
      label: p.label,
      kind: p.kind,
      baseUrl: p.baseUrl,
      model: p.model,
      key: '',
      allowHttpHost: p.allowHttp ? hostOf(p.baseUrl) : '',
    })
  } else {
    applyPreset('openai')
  }
})

function applyPreset(id: string) {
  const p = AI_PRESETS.find((x) => x.id === id)
  if (!p) return
  Object.assign(form, { preset: id, label: id === 'custom' ? '' : p.label, kind: p.kind, baseUrl: p.baseUrl, model: '', allowHttpHost: '' })
  models.value = []
}

function draft(): AiProvider {
  return {
    id: props.provider?.id || draftId,
    label: form.label,
    kind: form.kind,
    baseUrl: form.baseUrl,
    model: form.model,
    allowHttp: allowHttp.value,
  }
}

function validate(): boolean {
  if (!/^https?:\/\/[^/]+/i.test(form.baseUrl.trim())) {
    error.value = t('ai.baseUrlInvalid')
    return false
  }
  if (plainHttpHost(form.baseUrl) === 'remote' && !allowHttp.value) {
    error.value = t('ai.allowHttpRequired')
    return false
  }
  if (keyRequired.value && !form.key.trim() && !keyStored.value && !(draftId && ai.hasKey[draftId] && savedOrigin === originOf(form.baseUrl))) {
    error.value = t('ai.keyRequired')
    return false
  }
  return true
}

function showError(e: unknown) {
  const msg = errorMessage(e)
  if (msg.startsWith(PLAIN_HTTP_REFUSED)) {
    refusedHost.value = hostOf(form.baseUrl)
    error.value = t('ai.allowHttpRequired')
  } else {
    error.value = msg
  }
}

/** Saves first (the backend reads the key from the keychain), then lists the models. */
async function fetchModels() {
  error.value = null
  if (!validate()) return
  loadingModels.value = true
  try {
    const saved = await persist(false)
    const list = await aiModels(saved)
    models.value = list
    if (!list.length) error.value = t('ai.noModels')
    else if (!form.model || !list.includes(form.model)) form.model = list[0]
    ui.toast(t('ai.connectionOk', { n: list.length }), 'success')
  } catch (e) {
    showError(e)
  } finally {
    loadingModels.value = false
  }
}

async function persist(requireModel: boolean): Promise<AiProvider> {
  if (requireModel && !form.model.trim()) throw new Error(t('ai.modelRequired'))
  const key = form.key.trim() ? form.key : undefined
  const saved = await ai.saveProvider(draft(), key)
  draftId = saved.id
  savedOrigin = originOf(saved.baseUrl)
  form.key = ''
  return saved
}

async function submit() {
  error.value = null
  if (!validate()) return
  saving.value = true
  try {
    await persist(true)
    ui.toast(t('ai.providerSaved'), 'success')
    open.value = false
  } catch (e) {
    showError(e)
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent>
      <DialogHeader>
        <DialogTitle>{{ editing ? t('ai.editProvider') : t('ai.newProvider') }}</DialogTitle>
        <DialogDescription>{{ t('ai.providerHint') }}</DialogDescription>
      </DialogHeader>
      <form id="ai-provider-form" class="flex flex-col gap-4" novalidate @submit.prevent="submit">
        <Field :label="t('ai.preset')" for="ai-preset">
          <NativeSelect id="ai-preset" :model-value="form.preset" @update:model-value="(v) => applyPreset(String(v))">
            <option v-for="p in AI_PRESETS" :key="p.id" :value="p.id">{{ p.label }}</option>
          </NativeSelect>
        </Field>
        <div class="grid gap-4 medium:grid-cols-2">
          <Field :label="t('ai.label')" for="ai-label">
            <Input id="ai-label" v-model="form.label" :placeholder="preset.label" />
          </Field>
          <Field :label="t('ai.kind')" for="ai-kind">
            <NativeSelect id="ai-kind" v-model="form.kind">
              <option value="openai">{{ t('ai.kinds.openai') }}</option>
              <option value="anthropic">{{ t('ai.kinds.anthropic') }}</option>
              <option value="gemini">{{ t('ai.kinds.gemini') }}</option>
            </NativeSelect>
          </Field>
        </div>
        <Field :label="t('ai.baseUrl')" for="ai-base" :hint="t('ai.baseUrlHint')">
          <Input id="ai-base" v-model="form.baseUrl" class="font-mono" inputmode="url" autocapitalize="off" autocorrect="off" spellcheck="false" />
        </Field>
        <div v-if="showAllowHttp" class="flex items-start gap-3 rounded-md bg-surface px-4 py-3">
          <Checkbox id="ai-allow-http" v-model="allowHttp" class="mt-0.5" />
          <div class="flex flex-col gap-0.5">
            <Label for="ai-allow-http">{{ t('ai.allowHttp') }}</Label>
            <span class="text-xs text-on-surface-variant">{{ t('ai.allowHttpHint') }}</span>
          </div>
        </div>
        <Field
          :label="keyRequired ? t('ai.apiKey') : t('ai.apiKeyOptional')"
          for="ai-key"
          :hint="keyStored ? t('ai.keyStoredHint') : ai.keychain === false ? t('ai.keyMemoryHint') : t('ai.keyHint')"
        >
          <Input
            id="ai-key"
            v-model="form.key"
            type="password"
            class="font-mono"
            autocomplete="off"
            autocapitalize="off"
            spellcheck="false"
            :placeholder="keyStored ? '••••••••' : ''"
          />
        </Field>
        <p v-if="keyStored" class="-mt-2 flex items-center gap-1.5 px-1 text-xs text-on-surface-variant">
          <CircleCheck class="size-3.5" />
          {{ t('ai.keyStored') }}
        </p>
        <div class="flex flex-col gap-2 medium:flex-row medium:items-end">
          <Field :label="t('ai.model')" for="ai-model" class="flex-1">
            <NativeSelect v-if="models.length" id="ai-model" v-model="form.model">
              <option v-for="m in models" :key="m" :value="m">{{ m }}</option>
            </NativeSelect>
            <Input
              v-else
              id="ai-model"
              v-model="form.model"
              class="font-mono"
              :placeholder="preset.modelHint"
              autocapitalize="off"
              autocorrect="off"
              spellcheck="false"
            />
          </Field>
          <Button type="button" variant="secondary" :disabled="loadingModels" @click="fetchModels">
            <LoaderCircle v-if="loadingModels" class="animate-spin" />
            <ListRestart v-else />
            {{ t('ai.fetchModels') }}
          </Button>
        </div>
        <p v-if="error" role="alert" class="px-1 text-sm break-words text-error">{{ error }}</p>
      </form>
      <DialogFooter>
        <Button variant="outline" @click="open = false">{{ t('common.cancel') }}</Button>
        <Button type="submit" form="ai-provider-form" :disabled="saving">{{ t('common.save') }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
