<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { DialogContent, DialogOverlay, DialogPortal } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = withDefaults(defineProps<{ side?: 'bottom' | 'right'; class?: HTMLAttributes['class'] }>(), {
  side: 'bottom',
})
</script>

<template>
  <!-- MD3 modal bottom sheet (compact) / side sheet (medium+). -->
  <DialogPortal>
    <DialogOverlay
      class="fixed inset-0 z-50 bg-overlay backdrop-blur-[6px] data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=closed]:animate-out data-[state=closed]:fade-out-0"
    />
    <DialogContent
      data-slot="sheet-content"
      :class="
        cn(
          'fixed z-50 flex flex-col gap-4 bg-surface text-on-surface shadow-lg duration-300 ease-out-quint',
          'data-[state=open]:animate-in data-[state=closed]:animate-out',
          props.side === 'bottom' &&
            'inset-x-0 bottom-0 max-h-[85dvh] overflow-y-auto rounded-t-lg px-4 pt-2 pr-[max(1rem,env(safe-area-inset-right))] pb-[calc(1rem+env(safe-area-inset-bottom))] pl-[max(1rem,env(safe-area-inset-left))] data-[state=open]:slide-in-from-bottom data-[state=closed]:slide-out-to-bottom',
          props.side === 'right' &&
            'inset-y-3 right-3 w-[calc(100%-1.5rem)] max-w-sm overflow-y-auto rounded-lg p-6 pt-[calc(1.5rem+env(safe-area-inset-top))] data-[state=open]:slide-in-from-right data-[state=closed]:slide-out-to-right',
          props.class,
        )
      "
    >
      <div v-if="props.side === 'bottom'" class="mx-auto mt-1 mb-2 h-1 w-8 shrink-0 rounded-full bg-on-surface-variant/40" aria-hidden="true" />
      <slot />
    </DialogContent>
  </DialogPortal>
</template>
