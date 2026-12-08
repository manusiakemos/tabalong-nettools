import { defineStore } from 'pinia'
import { reactive } from 'vue'
import type { TaskKind } from '@/lib/ipc'

/** Which tools currently have a running task (shown as a dot in navigation). */
export const useActivityStore = defineStore('activity', () => {
  const running = reactive<Partial<Record<TaskKind, boolean>>>({})
  function set(kind: TaskKind, on: boolean) {
    running[kind] = on
  }
  return { running, set }
})
