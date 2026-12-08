<script setup lang="ts">
import { CircleCheck, CircleX, X } from 'lucide-vue-next'
import { useI18n } from 'vue-i18n'
import { useUiStore } from '@/stores/ui'

const ui = useUiStore()
const { t } = useI18n()
</script>

<template>
  <div
    class="pointer-events-none fixed inset-x-0 bottom-0 z-[60] flex flex-col items-center gap-2 px-4 pb-[calc(1rem+env(safe-area-inset-bottom))] md:items-end md:px-6"
    aria-live="polite"
  >
    <TransitionGroup
      enter-active-class="transition duration-200 ease-out"
      enter-from-class="translate-y-2 opacity-0"
      leave-active-class="transition duration-150 ease-in"
      leave-to-class="opacity-0"
    >
      <div
        v-for="toast in ui.toasts"
        :key="toast.id"
        :role="toast.variant === 'error' ? 'alert' : 'status'"
        class="pointer-events-auto flex w-full max-w-md items-start gap-2.5 rounded-lg border bg-popover px-3.5 py-3 text-sm text-popover-foreground shadow-lg"
      >
        <CircleCheck v-if="toast.variant === 'success'" class="mt-px size-4 shrink-0 text-success" />
        <CircleX v-else-if="toast.variant === 'error'" class="mt-px size-4 shrink-0 text-destructive" />
        <span class="min-w-0 flex-1 break-words">{{ toast.message }}</span>
        <button
          type="button"
          class="-m-1.5 inline-flex size-8 shrink-0 items-center justify-center rounded text-muted-foreground hover:text-foreground"
          :aria-label="t('common.close')"
          @click="ui.dismiss(toast.id)"
        >
          <X class="size-3.5" />
        </button>
      </div>
    </TransitionGroup>
  </div>
</template>
