<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { FileUp } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { SegmentedButtons, type SegmentOption } from '@/components/ui/segmented'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import Field from '@/components/Field.vue'
import type { SshCredential, SshCredentialKind, SshSecret } from '@/lib/ipc'
import { pickKeyFile } from '@/lib/files'
import { errorMessage } from '@/lib/format'
import { useSshStore } from '@/stores/ssh'
import { useUiStore } from '@/stores/ui'

/**
 * Add / edit a saved SSH credential. The secret goes to the OS keychain via
 * ssh_credential_save. When editing, empty secret fields keep the stored
 * secret (secret = null), unless the kind changed.
 */
const open = defineModel<boolean>('open', { default: false })
const props = defineProps<{ credential: SshCredential | null }>()

const { t } = useI18n()
const ssh = useSshStore()
const ui = useUiStore()

const form = reactive({ label: '', username: '', kind: 'password' as SshCredentialKind, password: '', privateKey: '', passphrase: '' })
const error = ref<string | null>(null)
const saving = ref(false)

const editing = computed(() => !!props.credential?.id)
/** Secret may be left empty only when editing without changing the kind. */
const secretOptional = computed(() => editing.value && props.credential?.kind === form.kind)
const kindOptions = computed<SegmentOption<SshCredentialKind>[]>(() => [
  { value: 'password', label: t('ssh.auth.password') },
  { value: 'key', label: t('ssh.auth.key') },
])

watch(open, (o) => {
  if (!o) {
    // Do not keep secrets around after the dialog closes.
    form.password = ''
    form.privateKey = ''
    form.passphrase = ''
    return
  }
  const c = props.credential
  form.label = c?.label ?? ''
  form.username = c?.username ?? ''
  form.kind = c?.kind ?? 'password'
  form.password = ''
  form.privateKey = ''
  form.passphrase = ''
  error.value = null
})

async function chooseKeyFile() {
  try {
    const text = await pickKeyFile()
    if (text !== null) form.privateKey = text
  } catch (e) {
    error.value = `${t('ssh.keyFileFailed')}: ${errorMessage(e)}`
  }
}

async function submit() {
  const label = form.label.trim()
  const username = form.username.trim()
  let secret: SshSecret | null = null
  if (form.kind === 'password' && form.password) secret = { password: form.password }
  if (form.kind === 'key' && form.privateKey.trim()) {
    secret = form.passphrase ? { privateKey: form.privateKey, passphrase: form.passphrase } : { privateKey: form.privateKey }
  }
  if (!label || !username || (!secret && !secretOptional.value)) {
    error.value = t('settings.credentialRequired')
    return
  }
  saving.value = true
  error.value = null
  try {
    const base = props.credential
    await ssh.saveCredential(
      {
        id: base?.id ?? '',
        label,
        username,
        kind: form.kind,
        keyType: base?.keyType ?? null,
        keyFingerprint: base?.keyFingerprint ?? null,
        createdAt: base?.createdAt ?? 0,
      },
      secret,
    )
    ui.toast(t('ssh.credentialSaved'), 'success')
    open.value = false
  } catch (e) {
    // e.g. the key could not be opened with the passphrase
    error.value = errorMessage(e)
  } finally {
    saving.value = false
  }
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent>
      <DialogHeader>
        <DialogTitle>{{ editing ? t('settings.editCredential') : t('settings.newCredential') }}</DialogTitle>
        <DialogDescription>{{ t('settings.credentialsHint') }}</DialogDescription>
      </DialogHeader>
      <form id="cred-form" class="flex flex-col gap-4" novalidate @submit.prevent="submit">
        <div class="grid gap-4 medium:grid-cols-2">
          <Field :label="t('settings.credentialLabel')" for="cr-label">
            <Input id="cr-label" v-model="form.label" :placeholder="t('settings.credentialLabelPlaceholder')" />
          </Field>
          <Field :label="t('ssh.username')" for="cr-user">
            <Input id="cr-user" v-model="form.username" class="font-mono" autocapitalize="off" autocorrect="off" spellcheck="false" />
          </Field>
        </div>
        <Field :label="t('settings.credentialKind')">
          <SegmentedButtons v-model="form.kind" :options="kindOptions" :label="t('settings.credentialKind')" class="w-full medium:w-auto medium:self-start" />
        </Field>
        <Field
          v-if="form.kind === 'password'"
          :label="t('ssh.password')"
          for="cr-pass"
          :hint="secretOptional ? t('settings.keepSecretHint') : undefined"
        >
          <Input id="cr-pass" v-model="form.password" type="password" autocomplete="new-password" />
        </Field>
        <template v-else>
          <Field :label="t('ssh.privateKey')" for="cr-key" :hint="secretOptional ? t('settings.keepSecretHint') : t('ssh.privateKeyHint')">
            <Textarea
              id="cr-key"
              v-model="form.privateKey"
              rows="4"
              class="font-mono text-xs medium:text-xs"
              :placeholder="t('ssh.privateKeyPlaceholder')"
              autocapitalize="off"
              autocorrect="off"
              spellcheck="false"
            />
          </Field>
          <div class="flex flex-col gap-4 medium:flex-row medium:items-start">
            <Button type="button" variant="secondary" class="medium:mt-[1.8125rem]" @click="chooseKeyFile">
              <FileUp />
              {{ t('ssh.pickKeyFile') }}
            </Button>
            <Field :label="t('ssh.passphrase')" for="cr-passphrase" :hint="t('ssh.passphraseHint')" class="flex-1">
              <Input id="cr-passphrase" v-model="form.passphrase" type="password" autocomplete="off" />
            </Field>
          </div>
        </template>
        <p v-if="credential?.keyFingerprint && form.kind === 'key'" class="px-1 font-mono text-xs break-all text-on-surface-variant">
          {{ credential.keyType }} {{ credential.keyFingerprint }}
        </p>
        <p v-if="error" class="px-1 text-sm text-error">{{ error }}</p>
      </form>
      <DialogFooter>
        <Button variant="outline" @click="open = false">{{ t('common.cancel') }}</Button>
        <Button type="submit" form="cred-form" :disabled="saving">{{ t('common.save') }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
