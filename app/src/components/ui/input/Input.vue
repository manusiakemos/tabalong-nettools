<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { cn } from '@/lib/utils'

const props = defineProps<{ class?: HTMLAttributes['class'] }>()
const model = defineModel<string | number>()
</script>

<template>
  <!--
    Antigravity `.input`: 44 px pill, 1px --outline border, focus = --on-surface
    border + 4px --state-focus halo. Text stays >= 16px on compact so iOS does
    not zoom on focus.
  -->
  <input
    v-model="model"
    data-slot="input"
    :class="
      cn(
        'flex h-11 w-full min-w-0 rounded-full border border-outline bg-surface px-5 text-base text-on-surface medium:text-sm',
        'transition-[border-color,box-shadow] duration-150 ease-out-quad outline-none',
        'placeholder:text-on-surface-variant/80 hover:border-on-surface/25',
        'focus-visible:border-on-surface focus-visible:shadow-[0_0_0_4px_var(--state-focus)] focus-visible:outline-none',
        'disabled:cursor-not-allowed disabled:bg-surface-container disabled:text-on-surface-variant',
        'aria-invalid:border-accent-red',
        props.class,
      )
    "
  />
</template>
