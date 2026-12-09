<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { CheckboxIndicator, CheckboxRoot } from 'reka-ui'
import { Check } from 'lucide-vue-next'
import { cn } from '@/lib/utils'

const props = defineProps<{ id?: string; disabled?: boolean; class?: HTMLAttributes['class'] }>()
const model = defineModel<boolean>({ default: false })
</script>

<template>
  <CheckboxRoot
    :id="props.id"
    data-slot="checkbox"
    :disabled="props.disabled"
    :model-value="model"
    :class="
      cn(
        'peer size-[18px] shrink-0 rounded-xs border-2 border-on-surface-variant bg-transparent transition-colors duration-150 ease-out-quad',
        'data-[state=checked]:border-primary data-[state=checked]:bg-primary data-[state=checked]:text-on-primary',
        'disabled:cursor-not-allowed disabled:opacity-40',
        props.class,
      )
    "
    @update:model-value="(v) => (model = v === true)"
  >
    <CheckboxIndicator class="flex items-center justify-center text-current">
      <Check class="size-3.5" :stroke-width="3" />
    </CheckboxIndicator>
  </CheckboxRoot>
</template>
