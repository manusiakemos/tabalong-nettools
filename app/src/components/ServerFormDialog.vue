<script setup lang="ts">
import { reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { NativeSelect } from '@/components/ui/native-select'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle, DialogDescription } from '@/components/ui/dialog'
import Field from './Field.vue'
import type { Server } from '@/lib/ipc'
import { errorMessage } from '@/lib/format'
import { useServersStore } from '@/stores/servers'
import { useUiStore } from '@/stores/ui'
import { useSshStore } from '@/stores/ssh'

const open = defineModel<boolean>('open', { default: false })
const props = defineProps<{ server: Server }>()
const emit = defineEmits<{ saved: [server: Server] }>()

const { t } = useI18n()
const servers = useServersStore()
const ui = useUiStore()
const ssh = useSshStore()

const form = reactive({
  name: '',
  host: '',
  port: '' as string | number,
  group: '',
  tags: '',
  notes: '',
  sshUser: '',
  sshCredentialId: '',
})
const error = ref<string | null>(null)
const saving = ref(false)

watch(open, (o) => {
  if (!o) return
  const s = props.server
  form.name = s.name
  form.host = s.host
  form.port = s.port ?? ''
  form.group = s.group
  form.tags = s.tags.join(', ')
  form.notes = s.notes
  form.sshUser = s.sshUser ?? ''
  form.sshCredentialId = s.sshCredentialId ?? ''
  error.value = null
  void ssh.loadCredentials()
  if (!servers.list.length) void servers.load()
})

async function submit() {
  const name = form.name.trim()
  const host = form.host.trim()
  if (!name || !host) {
    error.value = t('servers.nameRequired')
    return
  }
  const portRaw = String(form.port).trim()
  const port = portRaw === '' ? null : Number(portRaw)
  if (port !== null && (!Number.isInteger(port) || port < 1 || port > 65535)) {
    error.value = t('servers.portInvalid')
    return
  }
  saving.value = true
  try {
    const saved = await servers.save({
      ...props.server,
      name,
      host,
      port,
      group: form.group.trim(),
      tags: form.tags
        .split(',')
        .map((x) => x.trim())
        .filter(Boolean),
      notes: form.notes.trim(),
      sshUser: form.sshUser.trim() || null,
      sshCredentialId: form.sshCredentialId || null,
      sortOrder: props.server.id ? props.server.sortOrder : servers.list.length,
    })
    ui.toast(t('servers.saved'), 'success')
    emit('saved', saved)
    open.value = false
  } catch (e) {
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
        <DialogTitle>{{ server.id ? t('servers.editTitle') : t('servers.addTitle') }}</DialogTitle>
        <DialogDescription class="sr-only">{{ t('servers.emptyHint') }}</DialogDescription>
      </DialogHeader>
      <form id="server-form" class="grid gap-4 medium:grid-cols-6" @submit.prevent="submit">
        <Field :label="t('servers.name')" for="sv-name" class="medium:col-span-6">
          <Input id="sv-name" v-model="form.name" :placeholder="t('servers.namePlaceholder')" autocomplete="off" />
        </Field>
        <Field :label="t('servers.host')" for="sv-host" class="medium:col-span-4">
          <Input
            id="sv-host"
            v-model="form.host"
            class="font-mono"
            :placeholder="t('target.hostPlaceholder')"
            autocapitalize="off"
            autocorrect="off"
            spellcheck="false"
            inputmode="url"
          />
        </Field>
        <Field :label="`${t('servers.port')} (${t('common.optional')})`" for="sv-port" class="medium:col-span-2">
          <Input id="sv-port" v-model="form.port" class="font-mono" type="number" min="1" max="65535" inputmode="numeric" />
        </Field>
        <Field :label="t('servers.group')" for="sv-group" class="medium:col-span-3">
          <Input id="sv-group" v-model="form.group" list="sv-groups" :placeholder="t('servers.groupPlaceholder')" />
          <datalist id="sv-groups">
            <option v-for="g in servers.groups" :key="g" :value="g" />
          </datalist>
        </Field>
        <Field :label="t('servers.tags')" for="sv-tags" :hint="t('servers.tagsHint')" class="medium:col-span-3">
          <Input id="sv-tags" v-model="form.tags" autocapitalize="off" />
        </Field>
        <Field :label="`${t('servers.sshUser')} (${t('common.optional')})`" for="sv-sshuser" class="medium:col-span-3">
          <Input
            id="sv-sshuser"
            v-model="form.sshUser"
            class="font-mono"
            :placeholder="t('ssh.usernamePlaceholder')"
            autocapitalize="off"
            autocorrect="off"
            spellcheck="false"
          />
        </Field>
        <Field :label="t('servers.sshCredential')" for="sv-sshcred" class="medium:col-span-3">
          <NativeSelect id="sv-sshcred" v-model="form.sshCredentialId">
            <option value="">{{ t('servers.sshCredentialNone') }}</option>
            <option v-for="c in ssh.credentials" :key="c.id" :value="c.id">{{ c.label }} ({{ c.username }})</option>
            <!-- keep a credential that is no longer listed selectable, so saving does not drop it silently -->
            <option
              v-if="form.sshCredentialId && !ssh.credentials.some((c) => c.id === form.sshCredentialId)"
              :value="form.sshCredentialId"
            >
              {{ form.sshCredentialId }}
            </option>
          </NativeSelect>
        </Field>
        <Field :label="t('servers.notes')" for="sv-notes" class="medium:col-span-6">
          <Textarea id="sv-notes" v-model="form.notes" rows="3" />
        </Field>
        <p v-if="error" class="px-1 text-sm text-error medium:col-span-6">{{ error }}</p>
      </form>
      <DialogFooter>
        <Button variant="outline" @click="open = false">{{ t('common.cancel') }}</Button>
        <Button type="submit" form="server-form" :disabled="saving">{{ t('common.save') }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
