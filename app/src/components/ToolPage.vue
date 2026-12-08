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
  <div class="mx-auto flex w-full max-w-5xl flex-col gap-4 p-4 md:p-6">
    <form class="flex flex-col gap-3 rounded-lg border bg-card p-3 md:p-4" novalidate @submit.prevent="submit">
      <div class="flex flex-col gap-3 sm:flex-row sm:items-end">
        <div class="flex min-w-0 flex-1 flex-col gap-3 sm:flex-row sm:items-end">
          <slot name="target" />
        </div>
        <Button
          type="submit"
          class="sm:w-32"
          :variant="task.running ? 'destructive' : 'default'"
          :disabled="task.stopping || (!task.running && !canStart)"
        >
          <LoaderCircle v-if="task.stopping" class="animate-spin" />
          <Square v-else-if="task.running" class="fill-current" />
          <Play v-else class="fill-current" />
          {{ task.stopping ? t('common.stopping') : task.running ? t('common.stop') : (startLabel ?? t('common.start')) }}
        </Button>
      </div>

      <Collapsible v-if="!hideAdvanced && $slots.advanced" v-model:open="advancedOpen">
        <CollapsibleTrigger
          type="button"
          class="tap -mx-1 flex items-center gap-1.5 rounded-md px-1 text-sm text-muted-foreground hover:text-foreground md:min-h-8"
        >
          <ChevronDown class="size-4 transition-transform" :class="advancedOpen ? 'rotate-0' : '-rotate-90'" />
          {{ t('common.advanced') }}
        </CollapsibleTrigger>
        <CollapsibleContent class="overflow-hidden">
          <fieldset
            :disabled="task.running"
            class="grid grid-cols-2 gap-3 border-t pt-3 sm:grid-cols-3 lg:grid-cols-4 disabled:opacity-70"
          >
            <slot name="advanced" />
          </fieldset>
        </CollapsibleContent>
      </Collapsible>
    </form>

    <slot name="notice" />

    <div v-if="task.progress && (task.running || task.status)" class="flex flex-col gap-1.5" aria-live="polite">
      <Progress :model-value="pct" />
      <div class="flex justify-between font-mono text-xs text-muted-foreground tabular">
        <span>{{ t('task.progress', { done: task.progress.done, total: task.progress.total }) }}</span>
        <span v-if="task.running && task.progress.etaMs !== null">
          {{ t('task.eta', { eta: fmtDuration(task.progress.etaMs) }) }}
        </span>
      </div>
    </div>

    <TaskNotice :status="task.status" :error="task.error" :logs="task.logs" />

    <slot />

    <ResultActions
      v-if="hasOutput || task.status"
      class="pt-1"
      :report="report"
      :file-base="task.kind"
      :disabled="task.running || !hasOutput"
      :save-host="saveHost"
      :save-port="savePort"
    />
  </div>
</template>
