<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { ChevronLeft, Settings } from 'lucide-vue-next'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()

const isHome = computed(() => route.name === 'home')
const title = computed(() => t(route.meta.title ?? 'app.name'))

function back() {
  const prev = (window.history.state as { back?: string | null } | null)?.back
  if (prev) router.back()
  else void router.push(route.meta.parent ?? '/')
}
</script>

<template>
  <header class="sticky top-0 z-30 shrink-0 border-b bg-background/90 pt-safe pr-safe pl-safe backdrop-blur md:pl-0">
    <div class="flex h-14 items-center gap-1 px-1 md:h-12 md:px-6">
      <button
        v-if="!isHome"
        type="button"
        class="tap -mr-1 inline-flex items-center justify-center rounded-md text-primary md:hidden"
        :aria-label="t('nav.back')"
        @click="back"
      >
        <ChevronLeft class="size-6" />
      </button>
      <img v-else src="/favicon.svg" alt="" class="mx-3 size-7 rounded-md md:hidden" />
      <h1 class="min-w-0 flex-1 truncate text-base font-semibold md:text-sm" :class="isHome ? '' : 'md:pl-0'">
        {{ title }}
      </h1>
      <RouterLink
        v-if="isHome"
        to="/settings"
        class="tap inline-flex items-center justify-center rounded-md text-muted-foreground hover:text-foreground md:hidden"
        :aria-label="t('nav.settings')"
      >
        <Settings class="size-5" />
      </RouterLink>
    </div>
  </header>
</template>
