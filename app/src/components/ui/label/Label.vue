<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { Label, type LabelProps } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = defineProps<LabelProps & { class?: HTMLAttributes['class'] }>()
</script>

<template>
  <Label data-slot="label" :for="props.for" :class="cn('text-sm font-medium text-on-surface select-none', props.class)">
    <slot />
  </Label>
</template>
