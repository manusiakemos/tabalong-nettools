import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { isTauri, serverDelete, serverSave, serversImport, serversList, serversReorder, type Server } from '@/lib/ipc'

export const emptyServer = (): Server => ({
  id: '',
  name: '',
  host: '',
  port: null,
  group: '',
  tags: [],
  notes: '',
  sortOrder: 0,
})

export const useServersStore = defineStore('servers', () => {
  const list = ref<Server[]>([])
  const loading = ref(false)
  const error = ref<string | null>(null)

  const groups = computed(() => [...new Set(list.value.map((s) => s.group.trim()).filter(Boolean))].sort())

  async function load() {
    if (!isTauri()) return
    loading.value = true
    error.value = null
    try {
      list.value = (await serversList()).sort((a, b) => a.sortOrder - b.sortOrder)
    } catch (e) {
      error.value = String(e)
    } finally {
      loading.value = false
    }
  }

  async function save(server: Server) {
    const saved = await serverSave(server)
    const idx = list.value.findIndex((s) => s.id === saved.id)
    if (idx >= 0) list.value.splice(idx, 1, saved)
    else list.value.push(saved)
    return saved
  }

  async function remove(id: string) {
    await serverDelete(id)
    list.value = list.value.filter((s) => s.id !== id)
  }

  /** Move a server up/down among servers of the same group. */
  async function move(id: string, dir: -1 | 1) {
    const arr = [...list.value]
    const idx = arr.findIndex((s) => s.id === id)
    if (idx < 0) return
    const group = arr[idx].group.trim()
    let j = idx + dir
    while (j >= 0 && j < arr.length && arr[j].group.trim() !== group) j += dir
    if (j < 0 || j >= arr.length) return
    ;[arr[idx], arr[j]] = [arr[j], arr[idx]]
    arr.forEach((s, i) => (s.sortOrder = i))
    list.value = arr
    await serversReorder(arr.map((s) => s.id))
  }

  async function importMany(servers: Server[]) {
    const n = await serversImport(servers)
    await load()
    return n
  }

  return { list, loading, error, groups, load, save, remove, move, importMany }
})
