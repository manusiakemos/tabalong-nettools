<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { ChevronDown } from 'lucide-vue-next'
import { cn } from '@/lib/utils'

defineOptions({ inheritAttrs: false })
const props = defineProps<{ class?: HTMLAttributes['class'] }>()
const model = defineModel<string | number>()
</script>

<template>
  <div :class="cn('relative w-full', props.class)">
    <select
      v-bind="$attrs"
      v-model="model"
      data-slot="native-select"
      class="h-11 w-full appearance-none rounded-full border border-outline bg-surface pr-11 pl-5 text-base text-on-surface transition-[border-color,box-shadow] duration-150 ease-out-quad outline-none hover:border-on-surface/25 focus-visible:border-on-surface focus-visible:shadow-[0_0_0_4px_var(--state-focus)] disabled:bg-surface-container disabled:text-on-surface-variant medium:text-sm"
    >
      <slot />
    </select>
    <ChevronDown class="pointer-events-none absolute top-1/2 right-4 size-[18px] -translate-y-1/2 text-on-surface-variant" />
  </div>
</template>
