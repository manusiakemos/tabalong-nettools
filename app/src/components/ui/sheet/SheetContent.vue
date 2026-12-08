<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { DialogContent, DialogOverlay, DialogPortal } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = withDefaults(defineProps<{ side?: 'bottom' | 'right'; class?: HTMLAttributes['class'] }>(), {
  side: 'bottom',
})
</script>

<template>
  <DialogPortal>
    <DialogOverlay
      class="fixed inset-0 z-50 bg-black/50 data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=closed]:animate-out data-[state=closed]:fade-out-0"
    />
    <DialogContent
      data-slot="sheet-content"
      :class="
        cn(
          'fixed z-50 flex flex-col gap-3 bg-popover text-popover-foreground shadow-xl duration-200',
          'data-[state=open]:animate-in data-[state=closed]:animate-out',
          props.side === 'bottom' &&
            'inset-x-0 bottom-0 max-h-[85dvh] overflow-y-auto rounded-t-2xl border-t px-4 pt-3 pb-[calc(1rem+env(safe-area-inset-bottom))] data-[state=open]:slide-in-from-bottom data-[state=closed]:slide-out-to-bottom',
          props.side === 'right' &&
            'inset-y-0 right-0 w-full max-w-sm overflow-y-auto border-l p-5 pt-[calc(1.25rem+env(safe-area-inset-top))] data-[state=open]:slide-in-from-right data-[state=closed]:slide-out-to-right',
          props.class,
        )
      "
    >
      <div v-if="props.side === 'bottom'" class="mx-auto mb-1 h-1 w-10 shrink-0 rounded-full bg-muted-foreground/30" aria-hidden="true" />
      <slot />
    </DialogContent>
  </DialogPortal>
</template>
