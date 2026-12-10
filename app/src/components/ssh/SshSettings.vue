<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { KeyRound, Pencil, Plus, ShieldCheck, Trash2 } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import CredentialDialog from './CredentialDialog.vue'
import type { KnownHost, SshCredential } from '@/lib/ipc'
import { errorMessage, fmtDateTime } from '@/lib/format'
import { useSshStore } from '@/stores/ssh'
import { useUiStore } from '@/stores/ui'

/** Settings > SSH: saved credentials (keychain) and known hosts. */
const { t } = useI18n()
const ssh = useSshStore()
const ui = useUiStore()

const dialogOpen = ref(false)
const editing = ref<SshCredential | null>(null)

onMounted(() => {
  void ssh.loadCredentials()
  void ssh.loadKnownHosts()
})

function add() {
  editing.value = null
  dialogOpen.value = true
}
function edit(c: SshCredential) {
  editing.value = c
  dialogOpen.value = true
}

async function removeCredential(c: SshCredential) {
  const ok = await ui.confirm({
    title: t('settings.deleteCredentialTitle'),
    description: t('settings.deleteCredentialBody', { label: c.label }),
    confirmLabel: t('common.delete'),
    destructive: true,
  })
  if (!ok) return
  try {
    await ssh.deleteCredential(c.id)
    ui.toast(t('settings.credentialDeleted'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

async function removeHost(h: KnownHost) {
  const ok = await ui.confirm({
    title: t('settings.deleteKnownHostTitle'),
    description: t('settings.deleteKnownHostBody', { host: `${h.host}:${h.port}` }),
    confirmLabel: t('common.delete'),
    destructive: true,
  })
  if (!ok) return
  try {
    await ssh.deleteKnownHost(h.id)
    ui.toast(t('settings.knownHostDeleted'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

const iconBtn =
  'state-layer tap inline-flex shrink-0 items-center justify-center rounded-full text-on-surface-variant hover:text-on-surface medium:min-h-9 medium:min-w-9'
const row = 'flex flex-col gap-3 border-b border-outline-variant px-5 py-5 last:border-b-0 medium:px-6'
</script>

<template>
  <section>
    <h2 class="section-label mb-2 px-2">{{ t('settings.ssh') }}</h2>
    <div class="overflow-hidden rounded-lg bg-surface-container">
      <!-- Saved credentials -->
      <div :class="row">
        <div class="flex items-center gap-3">
          <span class="flex-1 text-sm font-medium">{{ t('settings.credentials') }}</span>
          <Button v-if="ssh.keychain !== false" size="sm" variant="secondary" @click="add">
            <Plus />
            {{ t('settings.addCredential') }}
          </Button>
        </div>
        <p class="text-xs text-on-surface-variant">
          {{ ssh.keychain === false ? t('ssh.keychainUnavailable') : t('settings.credentialsHint') }}
        </p>
        <ul v-if="ssh.credentials.length" class="-mx-2 flex flex-col">
          <li v-for="c in ssh.credentials" :key="c.id" class="flex items-center gap-3 rounded-md px-2 py-1.5">
            <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-full bg-surface ring-1 ring-outline-variant">
              <KeyRound class="size-[18px]" :stroke-width="1.7" />
            </span>
            <span class="flex min-w-0 flex-1 flex-col">
              <span class="truncate text-sm font-ui">{{ c.label }}</span>
              <span class="truncate font-mono text-xs text-on-surface-variant">
                {{ c.username }} · {{ c.kind === 'key' ? c.keyType || t('ssh.auth.key') : t('ssh.auth.password') }}
              </span>
            </span>
            <button v-if="ssh.keychain !== false" type="button" :class="iconBtn" :aria-label="`${t('common.edit')} ${c.label}`" @click="edit(c)">
              <Pencil class="size-4" />
            </button>
            <button type="button" :class="iconBtn" :aria-label="`${t('common.delete')} ${c.label}`" @click="removeCredential(c)">
              <Trash2 class="size-4" />
            </button>
          </li>
        </ul>
        <p v-else class="text-sm text-on-surface-variant">{{ t('settings.noCredentials') }}</p>
      </div>

      <!-- Known hosts -->
      <div :class="row">
        <span class="text-sm font-medium">{{ t('settings.knownHosts') }}</span>
        <p class="text-xs text-on-surface-variant">{{ t('settings.knownHostsHint') }}</p>
        <ul v-if="ssh.knownHosts.length" class="-mx-2 flex flex-col">
          <li v-for="h in ssh.knownHosts" :key="h.id" class="flex items-center gap-3 rounded-md px-2 py-1.5">
            <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-full bg-surface ring-1 ring-outline-variant">
              <ShieldCheck class="size-[18px]" :stroke-width="1.7" />
            </span>
            <span class="flex min-w-0 flex-1 flex-col gap-0.5">
              <span class="truncate font-mono text-sm">{{ h.host }}:{{ h.port }}</span>
              <span class="font-mono text-xs break-all text-on-surface-variant">{{ h.algorithm }} {{ h.fingerprint }}</span>
              <span class="text-xs text-on-surface-variant">{{ t('settings.addedAt', { date: fmtDateTime(h.addedAt) }) }}</span>
            </span>
            <button type="button" :class="iconBtn" :aria-label="`${t('common.delete')} ${h.host}:${h.port}`" @click="removeHost(h)">
              <Trash2 class="size-4" />
            </button>
          </li>
        </ul>
        <p v-else class="text-sm text-on-surface-variant">{{ t('settings.noKnownHosts') }}</p>
      </div>
    </div>
    <CredentialDialog v-model:open="dialogOpen" :credential="editing" />
  </section>
</template>
