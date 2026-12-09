<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ListItem from './ListItem.vue'
import type { TaskRow } from '@/lib/ipc'
import { toolByKind } from '@/lib/tools'
import { fmtDuration, fmtRelative } from '@/lib/format'

const props = defineProps<{ task: TaskRow }>()
const { t } = useI18n()
const tool = computed(() => toolByKind(props.task.kind))
const dot = { running: 'bg-accent-blue', ok: 'bg-accent-green', cancelled: 'bg-on-surface-variant/50', error: 'bg-accent-red' } as const
</script>

<template>
  <ListItem :to="{ name: 'task', params: { id: task.id } }" :icon="tool.icon" chevron>
    <template #badge>
      <span
        class="absolute -right-0.5 -bottom-0.5 size-2.5 rounded-full ring-2 ring-surface-container"
        :class="dot[task.status]"
        :title="t(`status.${task.status}`)"
      />
    </template>
    <template #headline>
      <span class="flex items-center gap-2">
        <span class="truncate text-base font-ui medium:text-sm">{{ t(`tools.${task.kind}.name`) }}</span>
        <span class="sr-only">{{ t(`status.${task.status}`) }}</span>
      </span>
    </template>
    <template #supporting>
      <span class="truncate font-mono text-sm text-on-surface-variant medium:text-xs">{{ task.target || '-' }}</span>
    </template>
    <template #trailing>
      <span class="flex shrink-0 flex-col items-end gap-0.5 text-xs text-on-surface-variant tabular">
        <span>{{ fmtRelative(task.startedAt) }}</span>
        <span class="font-mono">{{ fmtDuration(task.durationMs) }}</span>
      </span>
    </template>
  </ListItem>
</template>
