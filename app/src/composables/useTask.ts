import { onBeforeUnmount, reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  isTauri,
  runTask,
  type FinishStatus,
  type ItemMap,
  type LanscanItem,
  redactSshAuth,
  type SshParams,
  type ParamsMap,
  type RunningTask,
  type SummaryMap,
  type TaskHandlers,
  type TaskKind,
} from '@/lib/ipc'
import { errorMessage } from '@/lib/format'
import { useTasksStore } from '@/stores/tasks'
import { useActivityStore } from '@/stores/activity'

export interface TaskProgress {
  done: number
  total: number
  etaMs: number | null
}

export interface TaskState<K extends TaskKind = TaskKind> {
  kind: K
  running: boolean
  stopping: boolean
  taskId: string | null
  target: string
  params: ParamsMap[K] | null
  items: ItemMap[K][]
  summary: SummaryMap[K] | null
  status: FinishStatus | null
  error: string | null
  logs: string[]
  progress: TaskProgress | null
  startedAt: number | null
  finishedAt: number | null
  start(target: string, params: ParamsMap[K], extra?: Partial<TaskHandlers<K>>): Promise<void>
  stop(): Promise<void>
  input(data: Uint8Array | number[]): Promise<void>
  /** Telnet / SSH: report the terminal size (no-op when idle) */
  resize(cols: number, rows: number): Promise<void>
  reset(): void
}

/**
 * Runs one tool task at a time and exposes its streaming state.
 * Items are batched per animation frame so large scans do not block the UI.
 */
export function useTask<K extends TaskKind>(kind: K): TaskState<K> {
  const { t } = useI18n()
  const tasks = useTasksStore()
  const activity = useActivityStore()

  const items = shallowRef<ItemMap[K][]>([])
  const summary = shallowRef<SummaryMap[K] | null>(null)
  const logs = ref<string[]>([])
  let handle: RunningTask | null = null
  let buffer: ItemMap[K][] = []
  let frame = 0
  /**
   * LAN Scan items are upserts keyed by `ip`: ip -> index in `items`.
   * Wi-Fi keeps only the latest scan round, so monitoring does not grow without end.
   */
  const upsertIndex = new Map<string, number>()
  const upsertKey: ((it: ItemMap[K]) => string) | null =
    kind === 'lanscan' ? (it) => (it as unknown as LanscanItem).ip : kind === 'wifi' ? () => 'latest' : null

  function flush() {
    frame = 0
    if (!buffer.length) return
    // A new array each flush: result components get `items` as a prop, so an
    // in-place push would not re-render them until another prop changed.
    const arr = items.value.slice()
    for (const it of buffer) {
      if (upsertKey) {
        const key = upsertKey(it)
        const at = upsertIndex.get(key)
        if (at !== undefined) {
          arr[at] = it
          continue
        }
        upsertIndex.set(key, arr.length)
      }
      arr.push(it)
    }
    buffer = []
    items.value = arr
  }

  function schedule() {
    if (frame) return
    frame = requestAnimationFrame(flush)
    // rAF is paused while the window is hidden; make sure items still land.
    setTimeout(() => {
      if (frame) {
        cancelAnimationFrame(frame)
        flush()
      }
    }, 250)
  }

  const state = reactive({
    kind,
    running: false,
    stopping: false,
    taskId: null as string | null,
    target: '',
    params: null as ParamsMap[K] | null,
    items,
    summary,
    status: null as FinishStatus | null,
    error: null as string | null,
    logs,
    progress: null as TaskProgress | null,
    startedAt: null as number | null,
    finishedAt: null as number | null,
    start,
    stop,
    input,
    resize,
    reset,
  }) as unknown as TaskState<K>

  function reset() {
    buffer = []
    upsertIndex.clear()
    if (frame) cancelAnimationFrame(frame)
    frame = 0
    items.value = []
    summary.value = null
    logs.value = []
    state.status = null
    state.error = null
    state.progress = null
    state.taskId = null
    state.startedAt = null
    state.finishedAt = null
  }

  function finish(status: FinishStatus, sum: SummaryMap[K] | null, error: string | null) {
    flush()
    summary.value = sum
    state.status = status
    state.error = error
    state.running = false
    state.stopping = false
    state.finishedAt = Date.now()
    handle = null
    activity.set(kind, false)
    tasks.bump()
  }

  async function start(target: string, params: ParamsMap[K], extra: Partial<TaskHandlers<K>> = {}) {
    if (state.running) return
    reset()
    state.target = target
    // The full params (with SSH secrets) only go to runTask; state keeps a redacted copy.
    state.params =
      kind === 'ssh'
        ? ({ ...(params as SshParams), auth: redactSshAuth((params as SshParams).auth) } as ParamsMap[K])
        : params
    state.running = true
    state.startedAt = Date.now()
    activity.set(kind, true)

    if (!isTauri()) {
      finish('error', null, t('task.notInApp'))
      return
    }

    try {
      handle = await runTask(kind, target, params, {
        onStarted: (id) => {
          state.taskId = id
          extra.onStarted?.(id)
        },
        onItem: (it) => {
          buffer.push(it)
          schedule()
          extra.onItem?.(it)
        },
        onProgress: (p) => {
          let eta = p.etaMs
          if (eta === null && p.done > 0 && state.startedAt) {
            const elapsed = Date.now() - state.startedAt
            eta = Math.max(0, (elapsed / p.done) * (p.total - p.done))
          }
          state.progress = { done: p.done, total: p.total, etaMs: eta }
          extra.onProgress?.(p)
        },
        onLog: (m) => {
          // Wi-Fi monitoring can report the same problem every round.
          if (kind !== 'wifi' || logs.value[logs.value.length - 1] !== m) logs.value = [...logs.value, m]
          extra.onLog?.(m)
        },
        onOutput: (b) => extra.onOutput?.(b),
        onHostKey: (p) => extra.onHostKey?.(p),
        onConnected: (v) => extra.onConnected?.(v),
        onFinished: (f) => {
          finish(f.status, f.summary, f.error)
          extra.onFinished?.(f)
        },
      })
      state.taskId = handle.taskId
    } catch (e) {
      finish('error', null, `${t('task.startFailed')}: ${errorMessage(e)}`)
    }
  }

  async function stop() {
    if (!state.running || !handle) return
    state.stopping = true
    try {
      await handle.cancel()
    } catch (e) {
      state.stopping = false
      logs.value = [...logs.value, errorMessage(e)]
    }
  }

  async function resize(cols: number, rows: number) {
    if (handle && state.running) await handle.resize(cols, rows)
  }

  async function input(data: Uint8Array | number[]) {
    if (handle) await handle.input(data)
  }

  onBeforeUnmount(() => {
    // Views are kept alive, so this only runs when the app tears down.
    if (handle) void handle.cancel().catch(() => {})
  })

  return state
}
