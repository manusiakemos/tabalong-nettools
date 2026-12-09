<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { cn } from '@/lib/utils'
import { type BadgeVariants, badgeVariants, DOT } from '.'

const props = defineProps<{ variant?: BadgeVariants['variant']; class?: HTMLAttributes['class'] }>()
</script>

<template>
  <span data-slot="badge" :class="cn(badgeVariants({ variant }), props.class)">
    <span v-if="variant && DOT[variant]" class="size-1.5 shrink-0 rounded-full" :class="DOT[variant]" aria-hidden="true" />
    <slot />
  </span>
</template>
