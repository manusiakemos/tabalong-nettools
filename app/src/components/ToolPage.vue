<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ChevronDown, LoaderCircle, Play, Square } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Progress } from '@/components/ui/progress'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import TaskNotice from './TaskNotice.vue'
import ResultActions from './ResultActions.vue'
import type { TaskState } from '@/composables/useTask'
import { buildReport } from '@/lib/report'
import { fmtDuration } from '@/lib/format'

const props = defineProps<{
  task: TaskState
  canStart: boolean
  /** Host offered for "Save to My Server List" */
  saveHost?: string | null
  savePort?: number | null
  startLabel?: string
  hideAdvanced?: boolean
  /** progress line, for tools whose done/total are not item counts */
  formatProgress?: (done: number, total: number) => string
}>()
const emit = defineEmits<{ start: [] }>()
const { t } = useI18n()
const advancedOpen = ref(false)

const hasOutput = computed(() => props.task.items.length > 0 || !!props.task.summary)
const pct = computed(() => {
  const p = props.task.progress
  return p && p.total > 0 ? Math.min(100, (p.done / p.total) * 100) : 0
})

function submit() {
  if (props.task.running) void props.task.stop()
  else if (props.canStart) emit('start')
}

const report = () =>
  buildReport({
    kind: props.task.kind,
    target: props.task.target,
    startedAt: props.task.startedAt,
    status: props.task.status,
    error: props.task.error,
    items: props.task.items,
    summary: props.task.summary,
  })
</script>

<template>
  <div class="mx-auto flex w-full max-w-5xl flex-col gap-4 p-4 medium:gap-5 medium:p-6">
    <!-- Query card -->
    <form class="flex flex-col gap-4 rounded-lg bg-surface-container p-4 medium:p-6" novalidate @submit.prevent="submit">
      <div class="flex flex-col gap-4 medium:flex-row medium:items-end">
        <div class="flex min-w-0 flex-1 flex-col gap-4 medium:flex-row medium:items-end">
          <slot name="target" />
        </div>
        <Button
          type="submit"
          class="medium:min-w-32"
          :disabled="task.stopping || (!task.running && !canStart)"
        >
          <LoaderCircle v-if="task.stopping" class="animate-spin" />
          <Square v-else-if="task.running" class="size-3.5 fill-current" />
          <Play v-else class="size-3.5 fill-current" />
          {{ task.stopping ? t('common.stopping') : task.running ? t('common.stop') : (startLabel ?? t('common.start')) }}
        </Button>
      </div>

      <!-- Always-visible small option sets (filter chips, segmented buttons) -->
      <slot name="options" />

      <Collapsible v-if="!hideAdvanced && $slots.advanced" v-model:open="advancedOpen">
        <CollapsibleTrigger
          type="button"
          class="state-layer -ml-3 inline-flex min-h-11 items-center gap-1.5 rounded-full px-3 text-sm text-on-surface-variant hover:text-on-surface medium:min-h-9"
        >
          <ChevronDown
            class="size-4 transition-transform duration-300 ease-out-quint"
            :class="advancedOpen ? 'rotate-0' : '-rotate-90'"
          />
          {{ t('common.advanced') }}
        </CollapsibleTrigger>
        <CollapsibleContent class="overflow-hidden data-[state=closed]:animate-collapsible-up data-[state=open]:animate-collapsible-down">
          <fieldset
            :disabled="task.running"
            class="grid grid-cols-1 gap-4 border-t border-outline-variant pt-4 min-[420px]:grid-cols-2 medium:grid-cols-3 lg:grid-cols-4 disabled:opacity-60"
          >
            <slot name="advanced" />
          </fieldset>
        </CollapsibleContent>
      </Collapsible>
    </form>

    <slot name="notice" />

    <div
      v-if="task.progress && (task.running || task.status)"
      class="flex flex-col gap-2 rounded-lg bg-surface-container px-6 py-4"
      aria-live="polite"
    >
      <div class="flex items-baseline justify-between gap-3 text-xs text-on-surface-variant">
        <span class="font-mono tabular">
          {{
            formatProgress
              ? formatProgress(task.progress.done, task.progress.total)
              : t('task.progress', { done: task.progress.done, total: task.progress.total })
          }}
        </span>
        <span v-if="task.running && task.progress.etaMs !== null" class="tabular">
          {{ t('task.eta', { eta: fmtDuration(task.progress.etaMs) }) }}
        </span>
      </div>
      <Progress :model-value="pct" />
    </div>

    <!-- Tools with their own error codes replace the notice. -->
    <slot name="task-notice">
      <TaskNotice :status="task.status" :error="task.error" :logs="task.logs" />
    </slot>

    <slot />

    <ResultActions
      v-if="hasOutput || task.status"
      :report="report"
      :file-base="task.kind"
      :disabled="task.running || !hasOutput"
      :save-host="saveHost"
      :save-port="savePort"
    />
  </div>
</template>
