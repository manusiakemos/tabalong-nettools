<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { DialogClose, DialogContent, DialogOverlay, DialogPortal } from 'reka-ui'
import { X } from 'lucide-vue-next'
import { useI18n } from 'vue-i18n'
import { cn } from '@/lib/utils'

const props = withDefaults(
  defineProps<{ class?: HTMLAttributes['class']; showClose?: boolean; dismissable?: boolean }>(),
  { showClose: true, dismissable: true },
)
const emit = defineEmits<{ openAutoFocus: [e: Event] }>()
const { t } = useI18n()

function block(e: Event) {
  if (!props.dismissable) e.preventDefault()
}
</script>

<template>
  <!-- MD3 basic dialog structure; Antigravity surface, 24px radius, ambient --shadow-lg, frosted --overlay scrim. -->
  <DialogPortal>
    <DialogOverlay
      class="fixed inset-0 z-50 bg-overlay backdrop-blur-[6px] data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=closed]:animate-out data-[state=closed]:fade-out-0"
    />
    <DialogContent
      data-slot="dialog-content"
      :class="
        cn(
          'fixed top-1/2 left-1/2 z-50 grid max-h-[calc(100dvh-2rem-env(safe-area-inset-top)-env(safe-area-inset-bottom))] w-[calc(100%-2rem)] max-w-lg -translate-x-1/2 -translate-y-1/2 gap-6 overflow-y-auto rounded-lg bg-surface p-6 text-on-surface shadow-lg',
          'duration-300 ease-out-quint data-[state=open]:animate-in data-[state=open]:fade-in-0 data-[state=open]:zoom-in-[.97] data-[state=closed]:animate-out data-[state=closed]:fade-out-0 data-[state=closed]:zoom-out-[.97]',
          props.class,
        )
      "
      @pointer-down-outside="block"
      @escape-key-down="block"
      @open-auto-focus="(e: Event) => emit('openAutoFocus', e)"
    >
      <slot />
      <DialogClose
        v-if="showClose"
        class="state-layer tap absolute top-3 right-3 inline-flex items-center justify-center rounded-full text-on-surface-variant hover:text-on-surface"
        :aria-label="t('common.close')"
      >
        <X class="size-[18px]" />
      </DialogClose>
    </DialogContent>
  </DialogPortal>
</template>
