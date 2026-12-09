<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { ArrowLeft, Settings } from 'lucide-vue-next'
import AppMark from './AppMark.vue'
import { useWindowClass } from '@/composables/useWindowClass'

/**
 * MD3 small top app bar with the Antigravity `.topbar` treatment
 * (--overlay + blur, --nav-height). Compact: back arrow on pushed screens,
 * brand + settings on Home. Medium/expanded: title only (navigation lives in
 * the rail / drawer).
 */
const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const { compact } = useWindowClass()

const isHome = computed(() => route.name === 'home')
const title = computed(() => t(route.meta.title ?? 'app.name'))

function back() {
  const prev = (window.history.state as { back?: string | null } | null)?.back
  if (prev) router.back()
  else void router.push(route.meta.parent ?? '/')
}
</script>

<template>
  <header
    class="sticky top-0 z-30 shrink-0 border-b border-outline-variant bg-overlay pt-safe pr-safe backdrop-blur-[16px] backdrop-saturate-[180%] medium:pr-0"
    :class="compact ? 'pl-safe' : ''"
  >
    <div class="flex h-13 items-center gap-1 px-1 medium:px-6">
      <template v-if="compact">
        <button
          v-if="!isHome"
          type="button"
          class="state-layer tap inline-flex items-center justify-center rounded-full text-on-surface"
          :aria-label="t('nav.back')"
          @click="back"
        >
          <ArrowLeft class="size-[22px]" />
        </button>
        <span v-else class="ml-3 mr-1 inline-flex"><AppMark :size="26" /></span>
      </template>
      <h1 class="min-w-0 flex-1 truncate px-1 text-md font-ui">{{ title }}</h1>
      <RouterLink
        v-if="compact && isHome"
        to="/settings"
        class="state-layer tap inline-flex items-center justify-center rounded-full text-on-surface-variant hover:text-on-surface"
        :aria-label="t('nav.settings')"
      >
        <Settings class="size-[20px]" />
      </RouterLink>
    </div>
  </header>
</template>
