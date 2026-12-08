import { defineStore } from 'pinia'
import { ref } from 'vue'
import { isTauri, netInfo, type NetInfo } from '@/lib/ipc'

export const useNetStore = defineStore('net', () => {
  const info = ref<NetInfo | null>(null)
  const online = ref(navigator.onLine)
  let pending: Promise<NetInfo | null> | null = null

  window.addEventListener('online', () => (online.value = true))
  window.addEventListener('offline', () => (online.value = false))

  function load(force = false): Promise<NetInfo | null> {
    if (!isTauri()) return Promise.resolve(null)
    if (info.value && !force) return Promise.resolve(info.value)
    if (!pending || force) {
      pending = netInfo()
        .then((i) => (info.value = i))
        .catch((e) => {
          console.warn('net_info failed', e)
          return null
        })
        .finally(() => (pending = null))
    }
    return pending
  }

  return { info, online, load }
})
