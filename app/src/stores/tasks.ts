import { defineStore } from 'pinia'
import { ref } from 'vue'
import { isTauri, taskDelete, tasksClear, tasksList, type TaskKind, type TaskRow } from '@/lib/ipc'

export const useTasksStore = defineStore('tasks', () => {
  const list = ref<TaskRow[]>([])
  const loading = ref(false)
  const error = ref<string | null>(null)
  const filter = ref<TaskKind | ''>('')
  /** Increments whenever a task finishes, so views can refresh. */
  const version = ref(0)

  async function load(limit = 200) {
    if (!isTauri()) return
    loading.value = true
    error.value = null
    try {
      list.value = await tasksList(limit, filter.value || undefined)
    } catch (e) {
      error.value = String(e)
    } finally {
      loading.value = false
    }
  }

  async function remove(id: string) {
    await taskDelete(id)
    list.value = list.value.filter((t) => t.id !== id)
  }

  async function clear() {
    await tasksClear()
    list.value = []
  }

  function bump() {
    version.value++
  }

  return { list, loading, error, filter, version, load, remove, clear, bump }
})
