<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { ChevronRight } from 'lucide-vue-next'
import TaskStatusBadge from './TaskStatusBadge.vue'
import type { TaskRow } from '@/lib/ipc'
import { toolByKind } from '@/lib/tools'
import { fmtDuration, fmtRelative } from '@/lib/format'

const props = defineProps<{ task: TaskRow }>()
const { t } = useI18n()
const tool = computed(() => toolByKind(props.task.kind))
</script>

<template>
  <RouterLink
    :to="{ name: 'task', params: { id: task.id } }"
    class="flex min-h-14 items-center gap-3 px-4 py-2.5 hover:bg-muted/50 focus-visible:bg-muted/50"
  >
    <span class="flex size-9 shrink-0 items-center justify-center rounded-md bg-accent text-accent-foreground">
      <component :is="tool.icon" class="size-4" />
    </span>
    <span class="flex min-w-0 flex-1 flex-col">
      <span class="flex items-center gap-2">
        <span class="text-sm font-medium">{{ t(`tools.${task.kind}.name`) }}</span>
        <TaskStatusBadge :status="task.status" />
      </span>
      <span class="truncate font-mono text-xs text-muted-foreground">{{ task.target || '-' }}</span>
    </span>
    <span class="flex shrink-0 flex-col items-end text-xs text-muted-foreground tabular">
      <span>{{ fmtRelative(task.startedAt) }}</span>
      <span class="font-mono">{{ fmtDuration(task.durationMs) }}</span>
    </span>
    <ChevronRight class="size-4 shrink-0 text-muted-foreground/60" />
  </RouterLink>
</template>
