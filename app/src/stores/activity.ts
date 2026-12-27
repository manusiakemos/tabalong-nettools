import { defineStore } from 'pinia'
import { reactive } from 'vue'
import type { TaskKind } from '@/lib/ipc'
import type { ToolKind } from '@/lib/tools'

/** Which tools currently have a running task (shown as a dot in navigation). */
export const useActivityStore = defineStore('activity', () => {
  const running = reactive<Partial<Record<ToolKind, boolean>>>({})
  function set(kind: TaskKind, on: boolean) {
    running[kind] = on
  }
  return { running, set }
})
