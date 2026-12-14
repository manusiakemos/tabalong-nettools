<script setup lang="ts">
import { onActivated, onMounted, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowRight } from 'lucide-vue-next'
import ListItem from '@/components/ListItem.vue'
import TaskRowItem from '@/components/TaskRowItem.vue'
import { AI_SCREEN, DATA_SCREENS, SETTINGS_SCREEN, TOOLS } from '@/lib/tools'
import { useSettingsStore } from '@/stores/settings'
import { useTasksStore } from '@/stores/tasks'
import { useActivityStore } from '@/stores/activity'
import { useWindowClass } from '@/composables/useWindowClass'

const { t } = useI18n()
const tasks = useTasksStore()
const activity = useActivityStore()
const { compact } = useWindowClass()
const settings = useSettingsStore()

const refresh = () => void tasks.load(50)
onMounted(refresh)
onActivated(refresh)
watch(() => tasks.version, refresh)
</script>

<template>
  <div class="mx-auto flex w-full max-w-5xl flex-col gap-6 p-4 medium:gap-8 medium:p-6">
    <!-- Brand moment: the only spectrum on this screen -->
    <header class="flex flex-col gap-3 px-2 pt-2 medium:pt-4">
      <span class="h-1 w-12 rounded-full bg-[image:var(--gradient-spectrum)]" aria-hidden="true" />
      <p class="max-w-[22ch] text-2xl font-ui text-on-surface medium:text-3xl">{{ t('app.tagline') }}</p>
    </header>

    <!-- Tools -->
    <section class="flex flex-col gap-2">
      <h2 class="section-label px-2">{{ t('nav.tools') }}</h2>

      <!-- Compact: MD3 two-line list -->
      <ul v-if="compact" class="overflow-hidden rounded-lg bg-surface-container">
        <li v-for="tool in TOOLS" :key="tool.kind">
          <ListItem
            :to="tool.path"
            :icon="tool.icon"
            :headline="t(`tools.${tool.kind}.name`)"
            :supporting="t(`tools.${tool.kind}.desc`)"
            chevron
          >
            <template #badge>
              <span
                v-if="activity.running[tool.kind]"
                class="absolute -top-0.5 -right-0.5 size-2.5 animate-pulse rounded-full bg-on-surface ring-2 ring-surface-container"
              />
            </template>
          </ListItem>
        </li>
      </ul>

      <!-- Medium+: Antigravity cards -->
      <ul v-else class="grid grid-cols-2 gap-4 expanded:grid-cols-3">
        <li v-for="tool in TOOLS" :key="tool.kind">
          <RouterLink
            :to="tool.path"
            class="group flex h-full flex-col gap-3 rounded-lg bg-surface-container p-6 transition-colors duration-300 ease-out-quint hover:bg-surface-container-high"
          >
            <span
              class="relative inline-flex size-12 items-center justify-center rounded-full bg-surface shadow-sm ring-1 ring-outline-variant transition-transform duration-300 ease-out-expo group-hover:-translate-y-[3px]"
            >
              <component :is="tool.icon" class="size-5" :stroke-width="1.6" />
              <span
                v-if="activity.running[tool.kind]"
                class="absolute -top-0.5 -right-0.5 size-2.5 animate-pulse rounded-full bg-on-surface ring-2 ring-surface-container"
              />
            </span>
            <span class="text-md font-medium">{{ t(`tools.${tool.kind}.name`) }}</span>
            <span class="text-sm text-on-surface-variant">{{ t(`tools.${tool.kind}.desc`) }}</span>
          </RouterLink>
        </li>
      </ul>
    </section>

    <!-- Data screens: compact only (medium+ has them in the rail / drawer) -->
    <section v-if="compact" class="flex flex-col gap-2">
      <h2 class="section-label px-2">{{ t('nav.data') }}</h2>
      <ul class="overflow-hidden rounded-lg bg-surface-container">
        <li v-for="s in [...(settings.values.aiEnabled ? [AI_SCREEN] : []), ...DATA_SCREENS, SETTINGS_SCREEN]" :key="s.route">
          <ListItem :to="s.path" :icon="s.icon" :headline="t(s.key)" chevron />
        </li>
      </ul>
    </section>

    <!-- Recent -->
    <section v-if="tasks.list.length" class="flex flex-col gap-2">
      <div class="flex items-center justify-between px-2">
        <h2 class="section-label">{{ t('tasks.recent') }}</h2>
        <RouterLink
          to="/tasks"
          class="state-layer -mr-3 inline-flex min-h-11 items-center gap-1 rounded-full px-3 text-sm font-medium medium:min-h-9"
        >
          {{ t('tasks.seeAll') }}
          <ArrowRight class="size-4" />
        </RouterLink>
      </div>
      <ul class="overflow-hidden rounded-lg bg-surface-container">
        <li v-for="row in tasks.list.slice(0, 5)" :key="row.id" class="border-b border-outline-variant last:border-b-0">
          <TaskRowItem :task="row" />
        </li>
      </ul>
    </section>
  </div>
</template>
