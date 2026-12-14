<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import AppMark from './AppMark.vue'
import { AI_SCREEN, DATA_SCREENS, SETTINGS_SCREEN, TOOLS } from '@/lib/tools'
import { useSettingsStore } from '@/stores/settings'
import { useActivityStore } from '@/stores/activity'

/**
 * MD3 navigation for medium (rail, 80px) and expanded (standard drawer)
 * window classes. Antigravity colours: --surface-container panel, active
 * indicator on --surface-container-highest, state layers from --state-*.
 */
defineProps<{ variant: 'rail' | 'drawer' }>()
const { t } = useI18n()
const activity = useActivityStore()

const entries = [
  ...TOOLS.map((tool) => ({ key: tool.kind, path: tool.path, icon: tool.icon, label: `tools.${tool.kind}.name`, kind: tool.kind })),
]
const settings = useSettingsStore()
const data = computed(() =>
  [...(settings.values.aiEnabled ? [AI_SCREEN] : []), ...DATA_SCREENS].map((s) => ({ key: s.route, path: s.path, icon: s.icon, label: s.key })),
)
</script>

<template>
  <!-- Navigation rail -->
  <nav
    v-if="variant === 'rail'"
    class="flex h-full w-20 flex-col items-center gap-1 overflow-y-auto pt-[calc(env(safe-area-inset-top)+12px)] pb-[calc(env(safe-area-inset-bottom)+12px)]"
    :aria-label="t('nav.tools')"
  >
    <RouterLink to="/" class="tap mb-3 inline-flex items-center justify-center rounded-full" :aria-label="t('nav.home')">
      <AppMark :size="32" />
    </RouterLink>
    <RouterLink
      v-for="e in [...entries, ...data]"
      :key="e.key"
      v-slot="{ href, navigate, isActive }"
      :to="e.path"
      custom
    >
      <a
        :href="href"
        :aria-current="isActive ? 'page' : undefined"
        class="group flex w-full flex-col items-center gap-1 px-1 py-1 text-center"
        @click="navigate"
      >
        <span
          class="state-layer relative inline-flex h-8 w-14 items-center justify-center rounded-full transition-colors duration-300 ease-out-quint"
          :class="isActive ? 'bg-surface-container-highest text-on-surface' : 'text-on-surface-variant'"
        >
          <component :is="e.icon" class="size-[18px]" />
          <span
            v-if="'kind' in e && activity.running[e.kind]"
            class="absolute top-1 right-3 size-1.5 animate-pulse rounded-full bg-on-surface"
          />
        </span>
        <span
          class="line-clamp-2 text-xs leading-tight"
          :class="isActive ? 'font-medium text-on-surface' : 'text-on-surface-variant'"
        >
          {{ t(e.label) }}
        </span>
      </a>
    </RouterLink>
    <div class="mt-auto pt-2">
      <RouterLink v-slot="{ href, navigate, isActive }" :to="SETTINGS_SCREEN.path" custom>
        <a :href="href" :aria-current="isActive ? 'page' : undefined" class="flex flex-col items-center gap-1" @click="navigate">
          <span
            class="state-layer inline-flex h-8 w-14 items-center justify-center rounded-full"
            :class="isActive ? 'bg-surface-container-highest text-on-surface' : 'text-on-surface-variant'"
          >
            <component :is="SETTINGS_SCREEN.icon" class="size-[18px]" />
          </span>
          <span class="text-xs" :class="isActive ? 'font-medium text-on-surface' : 'text-on-surface-variant'">
            {{ t(SETTINGS_SCREEN.key) }}
          </span>
        </a>
      </RouterLink>
    </div>
  </nav>

  <!-- Standard navigation drawer -->
  <nav
    v-else
    class="flex h-full w-72 flex-col gap-1 overflow-y-auto px-3 pt-[calc(env(safe-area-inset-top)+12px)] pb-[calc(env(safe-area-inset-bottom)+12px)]"
    :aria-label="t('nav.tools')"
  >
    <RouterLink to="/" class="state-layer mb-4 flex h-14 items-center gap-3 rounded-full px-4">
      <AppMark :size="30" />
      <span class="text-md font-ui tracking-[-0.05px]">{{ t('app.name') }}</span>
    </RouterLink>

    <p class="section-label px-4 pb-1">{{ t('nav.tools') }}</p>
    <RouterLink v-for="e in entries" :key="e.key" v-slot="{ href, navigate, isActive }" :to="e.path" custom>
      <a
        :href="href"
        :aria-current="isActive ? 'page' : undefined"
        class="state-layer flex min-h-12 items-center gap-3 rounded-full px-4 text-sm transition-colors duration-300 ease-out-quint"
        :class="isActive ? 'bg-surface-container-highest font-medium text-on-surface' : 'text-on-surface-variant hover:text-on-surface'"
        @click="navigate"
      >
        <component :is="e.icon" class="size-[18px] shrink-0" />
        <span class="flex-1 truncate">{{ t(e.label) }}</span>
        <span v-if="activity.running[e.kind]" class="size-2 animate-pulse rounded-full bg-on-surface" />
      </a>
    </RouterLink>

    <p class="section-label mt-4 px-4 pb-1">{{ t('nav.data') }}</p>
    <RouterLink v-for="e in data" :key="e.key" v-slot="{ href, navigate, isActive }" :to="e.path" custom>
      <a
        :href="href"
        :aria-current="isActive ? 'page' : undefined"
        class="state-layer flex min-h-12 items-center gap-3 rounded-full px-4 text-sm transition-colors duration-300 ease-out-quint"
        :class="isActive ? 'bg-surface-container-highest font-medium text-on-surface' : 'text-on-surface-variant hover:text-on-surface'"
        @click="navigate"
      >
        <component :is="e.icon" class="size-[18px] shrink-0" />
        <span class="truncate">{{ t(e.label) }}</span>
      </a>
    </RouterLink>

    <div class="mt-auto pt-4">
      <RouterLink v-slot="{ href, navigate, isActive }" :to="SETTINGS_SCREEN.path" custom>
        <a
          :href="href"
          :aria-current="isActive ? 'page' : undefined"
          class="state-layer flex min-h-12 items-center gap-3 rounded-full px-4 text-sm"
          :class="isActive ? 'bg-surface-container-highest font-medium text-on-surface' : 'text-on-surface-variant hover:text-on-surface'"
          @click="navigate"
        >
          <component :is="SETTINGS_SCREEN.icon" class="size-[18px] shrink-0" />
          <span>{{ t(SETTINGS_SCREEN.key) }}</span>
        </a>
      </RouterLink>
    </div>
  </nav>
</template>
