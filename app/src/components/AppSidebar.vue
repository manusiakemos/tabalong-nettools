<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { DATA_SCREENS, SETTINGS_SCREEN, TOOLS } from '@/lib/tools'
import { useActivityStore } from '@/stores/activity'

const { t } = useI18n()
const activity = useActivityStore()

const item =
  'flex min-h-9 items-center gap-3 rounded-md px-2.5 text-sm text-foreground/80 hover:bg-muted hover:text-foreground'
const active = 'bg-accent font-medium text-accent-foreground hover:bg-accent hover:text-accent-foreground'
</script>

<template>
  <nav class="flex h-full flex-col gap-4 overflow-y-auto px-3 pb-3" :aria-label="t('nav.tools')">
    <RouterLink to="/" class="flex items-center gap-2.5 px-2.5 pt-4 pb-1">
      <img src="/favicon.svg" alt="" class="size-7 rounded-md" />
      <span class="text-sm leading-tight font-semibold">{{ t('app.name') }}</span>
    </RouterLink>

    <div class="flex flex-col gap-0.5">
      <p class="px-2.5 pb-1 text-[0.6875rem] font-semibold tracking-wider text-muted-foreground uppercase">{{ t('nav.tools') }}</p>
      <RouterLink v-for="tool in TOOLS" :key="tool.kind" :to="tool.path" :class="item" :active-class="active">
        <component :is="tool.icon" class="size-4 shrink-0" />
        <span class="flex-1 truncate">{{ t(`tools.${tool.kind}.name`) }}</span>
        <span v-if="activity.running[tool.kind]" class="size-2 animate-pulse rounded-full bg-primary" />
      </RouterLink>
    </div>

    <div class="flex flex-col gap-0.5">
      <p class="px-2.5 pb-1 text-[0.6875rem] font-semibold tracking-wider text-muted-foreground uppercase">{{ t('nav.data') }}</p>
      <RouterLink v-for="s in DATA_SCREENS" :key="s.route" :to="s.path" :class="item" :active-class="active">
        <component :is="s.icon" class="size-4 shrink-0" />
        <span class="truncate">{{ t(s.key) }}</span>
      </RouterLink>
    </div>

    <div class="mt-auto">
      <RouterLink :to="SETTINGS_SCREEN.path" :class="item" :active-class="active">
        <component :is="SETTINGS_SCREEN.icon" class="size-4 shrink-0" />
        <span>{{ t(SETTINGS_SCREEN.key) }}</span>
      </RouterLink>
    </div>
  </nav>
</template>
