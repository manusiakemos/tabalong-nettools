import { defineStore } from 'pinia'
import { computed, ref, shallowRef } from 'vue'
import { check, type Update } from '@tauri-apps/plugin-updater'
import { relaunch } from '@tauri-apps/plugin-process'
import { isTauri } from '@/lib/ipc'
import { isDesktop } from '@/lib/platform'
import { errorMessage } from '@/lib/format'
import { useSettingsStore } from './settings'

export type UpdateStatus = 'idle' | 'checking' | 'none' | 'available' | 'downloading' | 'installing' | 'error'

const LAST_CHECK_KEY = 'nettools.updateCheckedAt'
const DAY_MS = 24 * 60 * 60 * 1000

/**
 * Desktop in-app updates (tauri-plugin-updater). Mobile builds are updated
 * through the app stores, so everything here is a no-op there.
 */
export const useUpdaterStore = defineStore('updater', () => {
  const supported = isTauri() && isDesktop()
  const status = ref<UpdateStatus>('idle')
  const update = shallowRef<Update | null>(null)
  const error = ref<string | null>(null)
  const downloaded = ref(0)
  const total = ref<number | null>(null)
  const dialogOpen = ref(false)
  const lastChecked = ref<number | null>(Number(localStorage.getItem(LAST_CHECK_KEY)) || null)

  const busy = computed(() => ['checking', 'downloading', 'installing'].includes(status.value))
  const pct = computed(() => (total.value ? Math.min(100, (downloaded.value / total.value) * 100) : null))

  /** `manual` opens the dialog for "no update" and errors too; a background check stays silent. */
  async function checkNow(manual = false): Promise<void> {
    if (!supported || busy.value) return
    status.value = 'checking'
    error.value = null
    try {
      const found = await check({ timeout: 30_000 })
      lastChecked.value = Date.now()
      localStorage.setItem(LAST_CHECK_KEY, String(lastChecked.value))
      if (update.value && update.value !== found) void update.value.close()
      update.value = found
      status.value = found ? 'available' : 'none'
      if (found || manual) dialogOpen.value = true
    } catch (e) {
      status.value = 'error'
      error.value = errorMessage(e)
      if (manual) dialogOpen.value = true
    }
  }

  /** Background check on start-up, at most once a day and only when enabled. */
  function checkOnStartup() {
    if (!supported || !useSettingsStore().values.autoUpdate) return
    if (lastChecked.value && Date.now() - lastChecked.value < DAY_MS) return
    void checkNow(false)
  }

  async function install(): Promise<void> {
    const u = update.value
    if (!u || busy.value) return
    status.value = 'downloading'
    error.value = null
    downloaded.value = 0
    total.value = null
    try {
      await u.downloadAndInstall((ev) => {
        if (ev.event === 'Started') total.value = ev.data.contentLength ?? null
        else if (ev.event === 'Progress') downloaded.value += ev.data.chunkLength
        else if (ev.event === 'Finished') status.value = 'installing'
      })
      // Windows quits by itself to run the installer; macOS and Linux need a restart.
      await relaunch()
    } catch (e) {
      status.value = 'error'
      error.value = errorMessage(e)
    }
  }

  function dismiss() {
    if (status.value === 'downloading' || status.value === 'installing') return
    dialogOpen.value = false
  }

  return { supported, status, update, error, downloaded, total, pct, busy, dialogOpen, lastChecked, checkNow, checkOnStartup, install, dismiss }
})
