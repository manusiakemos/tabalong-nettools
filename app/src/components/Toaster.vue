<script setup lang="ts">
import { X } from 'lucide-vue-next'
import { useI18n } from 'vue-i18n'
import { useUiStore } from '@/stores/ui'

/**
 * MD3 snackbar with Antigravity `.toast` colours: --inverse-surface,
 * --shadow-lg, enters with --ease-out-quint. Status shows as a small dot.
 */
const ui = useUiStore()
const { t } = useI18n()
</script>

<template>
  <div
    class="pointer-events-none fixed inset-x-0 bottom-0 z-[60] flex flex-col items-center gap-2 px-4 pb-[calc(1rem+env(safe-area-inset-bottom))] medium:px-6"
    aria-live="polite"
  >
    <TransitionGroup
      enter-active-class="transition duration-300 ease-out-quint"
      enter-from-class="translate-y-3 opacity-0"
      leave-active-class="transition duration-150 ease-out-quad"
      leave-to-class="opacity-0"
    >
      <div
        v-for="toast in ui.toasts"
        :key="toast.id"
        :role="toast.variant === 'error' ? 'alert' : 'status'"
        class="pointer-events-auto flex w-full max-w-[34rem] items-center gap-3 rounded-lg bg-inverse-surface py-2 pr-2 pl-5 text-sm text-inverse-on-surface shadow-lg"
      >
        <span
          v-if="toast.variant !== 'default'"
          class="size-2 shrink-0 rounded-full"
          :class="toast.variant === 'success' ? 'bg-accent-green' : 'bg-accent-red'"
          aria-hidden="true"
        />
        <span class="min-w-0 flex-1 py-1.5 break-words">{{ toast.message }}</span>
        <button
          type="button"
          class="tap inline-flex shrink-0 items-center justify-center rounded-full text-inverse-on-surface/70 transition-colors hover:bg-inverse-on-surface/10 hover:text-inverse-on-surface"
          :aria-label="t('common.close')"
        @click="ui.dismiss(toast.id)"
        >
          <X class="size-[18px]" />
        </button>
      </div>
    </TransitionGroup>
  </div>
</template>
