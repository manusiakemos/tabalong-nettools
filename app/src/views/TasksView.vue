<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { History, Trash2 } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { NativeSelect } from '@/components/ui/native-select'
import EmptyState from '@/components/EmptyState.vue'
import TaskRowItem from '@/components/TaskRowItem.vue'
import { TASK_KINDS } from '@/lib/ipc'
import { errorMessage } from '@/lib/format'
import { useTasksStore } from '@/stores/tasks'
import { useSettingsStore } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'

const { t } = useI18n()
const tasks = useTasksStore()
const settings = useSettingsStore()
const ui = useUiStore()

const refresh = () => void tasks.load(settings.values.retentionMax || 500)
onMounted(refresh)
onActivated(refresh)
watch(() => [tasks.filter, tasks.version], refresh)

async function clearAll() {
  const ok = await ui.confirm({
    title: t('tasks.clearTitle'),
    description: t('tasks.clearBody'),
    confirmLabel: t('tasks.clearAll'),
    destructive: true,
  })
  if (!ok) return
  try {
    await tasks.clear()
    ui.toast(t('tasks.cleared'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}
</script>

<template>
  <div class="mx-auto flex w-full max-w-5xl flex-col gap-4 p-4 medium:p-6">
    <div class="flex items-center gap-2">
      <NativeSelect v-model="tasks.filter" class="max-w-64" :aria-label="t('tasks.filter')">
        <option value="">{{ t('tasks.all') }}</option>
        <option v-for="k in TASK_KINDS" :key="k" :value="k">{{ t(`tools.${k}.name`) }}</option>
      </NativeSelect>
      <Button variant="ghost" class="ml-auto" :disabled="!tasks.list.length" @click="clearAll">
        <Trash2 />
        <span class="hidden min-[420px]:inline">{{ t('tasks.clearAll') }}</span>
      </Button>
    </div>

    <p v-if="tasks.error" role="alert" class="flex gap-3 rounded-lg bg-surface-container px-6 py-4 text-sm">
      <span class="mt-1.5 size-2 shrink-0 rounded-full bg-accent-red" aria-hidden="true" />
      <span>{{ t('tasks.loadFailed') }}: <span class="font-mono text-xs text-on-surface-variant">{{ tasks.error }}</span></span>
    </p>

    <ul v-if="tasks.list.length" class="overflow-hidden rounded-lg bg-surface-container">
      <li v-for="row in tasks.list" :key="row.id" class="border-b border-outline-variant last:border-b-0">
        <TaskRowItem :task="row" />
      </li>
    </ul>
    <EmptyState v-else-if="!tasks.loading" :icon="History" :title="t('tasks.empty')" :hint="t('tasks.emptyHint')" />
  </div>
</template>
