<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { ProgressIndicator, ProgressRoot } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = withDefaults(defineProps<{ modelValue?: number | null; max?: number; class?: HTMLAttributes['class'] }>(), {
  modelValue: 0,
  max: 100,
})
</script>

<template>
  <ProgressRoot
    data-slot="progress"
    :model-value="props.modelValue"
    :max="props.max"
    :class="cn('relative h-1.5 w-full overflow-hidden rounded-full bg-muted', props.class)"
  >
    <ProgressIndicator
      class="h-full w-full flex-1 bg-primary transition-transform duration-300"
      :style="`transform: translateX(-${100 - ((props.modelValue ?? 0) / props.max) * 100}%);`"
    />
  </ProgressRoot>
</template>
