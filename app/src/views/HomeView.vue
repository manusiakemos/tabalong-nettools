<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ChevronRight } from 'lucide-vue-next'
import TaskRowItem from '@/components/TaskRowItem.vue'
import { DATA_SCREENS, SETTINGS_SCREEN, TOOLS } from '@/lib/tools'
import { useTasksStore } from '@/stores/tasks'
import { useActivityStore } from '@/stores/activity'

const { t } = useI18n()
const tasks = useTasksStore()
const activity = useActivityStore()

const refresh = () => void tasks.load(50)
onMounted(refresh)
onActivated(refresh)
watch(() => tasks.version, refresh)
</script>

<template>
  <div class="mx-auto flex w-full max-w-5xl flex-col gap-6 p-4 md:p-6">
    <!-- Tools -->
    <section>
      <h2 class="mb-2 px-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase">{{ t('nav.tools') }}</h2>
      <ul class="overflow-hidden rounded-lg border bg-card md:grid md:grid-cols-2 md:gap-px md:bg-border xl:grid-cols-3">
        <li v-for="tool in TOOLS" :key="tool.kind" class="border-b last:border-b-0 md:border-b-0 md:bg-card">
          <RouterLink
            :to="tool.path"
            class="group flex min-h-16 items-center gap-3 px-4 py-3 hover:bg-muted/50 focus-visible:bg-muted/50 md:min-h-20"
          >
            <span class="relative flex size-10 shrink-0 items-center justify-center rounded-lg bg-primary/10 text-primary">
              <component :is="tool.icon" class="size-5" />
              <span
                v-if="activity.running[tool.kind]"
                class="absolute -top-0.5 -right-0.5 size-2.5 animate-pulse rounded-full bg-primary ring-2 ring-card"
              />
            </span>
            <span class="flex min-w-0 flex-1 flex-col">
              <span class="font-medium">{{ t(`tools.${tool.kind}.name`) }}</span>
              <span class="text-sm text-muted-foreground">{{ t(`tools.${tool.kind}.desc`) }}</span>
            </span>
            <ChevronRight class="size-4 shrink-0 text-muted-foreground/60 md:hidden" />
          </RouterLink>
        </li>
      </ul>
    </section>

    <!-- Data screens: mobile only (desktop has them in the sidebar) -->
    <section class="md:hidden">
      <h2 class="mb-2 px-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase">{{ t('nav.data') }}</h2>
      <ul class="overflow-hidden rounded-lg border bg-card">
        <li v-for="s in [...DATA_SCREENS, SETTINGS_SCREEN]" :key="s.route" class="border-b last:border-b-0">
          <RouterLink :to="s.path" class="flex min-h-14 items-center gap-3 px-4 py-3 hover:bg-muted/50">
            <span class="flex size-10 shrink-0 items-center justify-center rounded-lg bg-muted text-muted-foreground">
              <component :is="s.icon" class="size-5" />
            </span>
            <span class="flex-1 font-medium">{{ t(s.key) }}</span>
            <ChevronRight class="size-4 text-muted-foreground/60" />
          </RouterLink>
        </li>
      </ul>
    </section>

    <!-- Recent -->
    <section v-if="tasks.list.length">
      <div class="mb-2 flex items-center justify-between px-1">
        <h2 class="text-xs font-semibold tracking-wide text-muted-foreground uppercase">{{ t('tasks.recent') }}</h2>
        <RouterLink to="/tasks" class="tap -my-3 inline-flex items-center text-sm text-primary hover:underline md:min-h-0">
          {{ t('tasks.seeAll') }}
        </RouterLink>
      </div>
      <ul class="overflow-hidden rounded-lg border bg-card">
        <li v-for="row in tasks.list.slice(0, 5)" :key="row.id" class="border-b last:border-b-0">
          <TaskRowItem :task="row" />
        </li>
      </ul>
    </section>

    <p class="px-1 pb-2 text-center text-xs text-muted-foreground">{{ t('app.tagline') }}</p>
  </div>
</template>
