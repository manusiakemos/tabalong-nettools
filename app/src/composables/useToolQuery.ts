import { watch } from 'vue'
import { useRoute, useRouter } from 'vue-router'
import { useI18n } from 'vue-i18n'
import { isTauri, taskGet, type ParamsMap, type TaskKind } from '@/lib/ipc'
import { errorMessage } from '@/lib/format'
import { useUiStore } from '@/stores/ui'

interface Options<K extends TaskKind> {
  /**
   * `?host=` / `?port=` from a saved server. `extra` carries the other string
   * query values (SSH: `user`, `credentialId`).
   */
  onPrefill: (host: string | null, port: number | null, extra: Record<string, string>) => void
  /** `?rerun=<taskId>`: params loaded via task_get */
  onRerun: (params: ParamsMap[K], target: string) => void
}

/**
 * Applies route query once, then clears it so the kept-alive view can
 * receive the same query again later.
 */
export function useToolQuery<K extends TaskKind>(kind: K, opts: Options<K>) {
  const route = useRoute()
  const router = useRouter()
  const ui = useUiStore()
  const { t } = useI18n()

  watch(
    () => route.query,
    async (q) => {
      if (route.name !== kind) return
      const rerun = typeof q.rerun === 'string' ? q.rerun : null
      const host = typeof q.host === 'string' ? q.host : null
      const portStr = typeof q.port === 'string' ? q.port : null
      const extra: Record<string, string> = {}
      for (const [k, v] of Object.entries(q)) {
        if (k !== 'host' && k !== 'port' && k !== 'rerun' && typeof v === 'string') extra[k] = v
      }
      if (!rerun && host === null && portStr === null && !Object.keys(extra).length) return

      if (rerun) {
        if (isTauri()) {
          try {
            const row = await taskGet(rerun)
            if (row.kind === kind) opts.onRerun(row.params as ParamsMap[K], row.target)
          } catch (e) {
            ui.toast(`${t('tasks.notFound')}: ${errorMessage(e)}`, 'error')
          }
        }
      } else {
        const port = portStr ? Number(portStr) : null
        opts.onPrefill(host, port && Number.isFinite(port) ? port : null, extra)
      }
      void router.replace({ name: kind, query: {} })
    },
    { immediate: true },
  )
}
