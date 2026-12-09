<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { cn } from '@/lib/utils'

const props = defineProps<{ class?: HTMLAttributes['class'] }>()
const model = defineModel<string>()
</script>

<template>
  <textarea
    v-model="model"
    data-slot="textarea"
    :class="
      cn(
        'flex min-h-24 w-full rounded-md border border-outline bg-surface px-5 py-3 text-base text-on-surface medium:text-sm',
        'transition-[border-color,box-shadow] duration-150 ease-out-quad outline-none',
        'placeholder:text-on-surface-variant/80 hover:border-on-surface/25',
        'focus-visible:border-on-surface focus-visible:shadow-[0_0_0_4px_var(--state-focus)] focus-visible:outline-none',
        props.class,
      )
    "
  />
</template>
