<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { Check } from 'lucide-vue-next'
import { cn } from '@/lib/utils'

/**
 * MD3 filter chip with the Antigravity `.chip` look: 32px pill, --outline
 * border; selected = --primary fill. The hit area is padded to 44px.
 */
const props = defineProps<{
  selected: boolean
  disabled?: boolean
  mono?: boolean
  /** single-select group: role=radio + aria-checked instead of aria-pressed */
  radio?: boolean
  class?: HTMLAttributes['class']
}>()
defineEmits<{ toggle: [] }>()
</script>

<template>
  <button
    type="button"
    :role="radio ? 'radio' : undefined"
    :aria-checked="radio ? props.selected : undefined"
    :aria-pressed="radio ? undefined : props.selected"
    :disabled="disabled"
    :class="
      cn(
        'relative inline-flex h-8 items-center gap-1.5 rounded-full border px-3.5 text-sm whitespace-nowrap transition-colors duration-150 ease-out-quad',
        'after:absolute after:-inset-y-1.5 after:inset-x-0 after:content-[\'\']',
        selected
          ? 'border-transparent bg-primary text-on-primary hover:bg-primary-hover'
          : 'border-outline bg-surface text-on-surface hover:bg-state-hover active:bg-state-pressed',
        mono && 'font-mono',
        disabled && 'pointer-events-none opacity-40',
        props.class,
      )
    "
    @click="$emit('toggle')"
  >
    <Check v-if="selected" class="-ml-0.5 size-4" :stroke-width="2" />
    <slot />
  </button>
</template>
