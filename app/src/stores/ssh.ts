import { defineStore } from 'pinia'
import { ref } from 'vue'
import {
  isTauri,
  keychainAvailable,
  knownHostDelete,
  knownHostsList,
  sshCredentialDelete,
  sshCredentialSave,
  sshCredentialsList,
  type KnownHost,
  type SshCredential,
  type SshSecret,
} from '@/lib/ipc'

/** Saved SSH credentials (metadata only; secrets live in the OS keychain) and known hosts. */
export const useSshStore = defineStore('ssh', () => {
  const credentials = ref<SshCredential[]>([])
  const knownHosts = ref<KnownHost[]>([])
  /** null until checked */
  const keychain = ref<boolean | null>(null)
  const error = ref<string | null>(null)

  async function loadCredentials() {
    if (!isTauri()) return
    try {
      if (keychain.value === null) keychain.value = await keychainAvailable().catch(() => false)
      credentials.value = (await sshCredentialsList()).sort((a, b) => a.label.localeCompare(b.label))
      error.value = null
    } catch (e) {
      error.value = String(e)
    }
  }

  async function loadKnownHosts() {
    if (!isTauri()) return
    try {
      knownHosts.value = (await knownHostsList()).sort((a, b) => `${a.host}:${a.port}`.localeCompare(`${b.host}:${b.port}`))
    } catch (e) {
      error.value = String(e)
    }
  }

  async function saveCredential(credential: SshCredential, secret: SshSecret | null) {
    const saved = await sshCredentialSave(credential, secret)
    const i = credentials.value.findIndex((c) => c.id === saved.id)
    if (i >= 0) credentials.value.splice(i, 1, saved)
    else credentials.value.push(saved)
    return saved
  }

  async function deleteCredential(id: string) {
    await sshCredentialDelete(id)
    credentials.value = credentials.value.filter((c) => c.id !== id)
  }

  async function deleteKnownHost(id: string) {
    await knownHostDelete(id)
    knownHosts.value = knownHosts.value.filter((h) => h.id !== id)
  }

  return { credentials, knownHosts, keychain, error, loadCredentials, loadKnownHosts, saveCredential, deleteCredential, deleteKnownHost }
})
