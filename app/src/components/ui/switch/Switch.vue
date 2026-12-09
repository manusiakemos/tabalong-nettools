<script setup lang="ts">
import type { HTMLAttributes } from 'vue'
import { SwitchRoot, SwitchThumb } from 'reka-ui'
import { cn } from '@/lib/utils'

const props = defineProps<{ id?: string; disabled?: boolean; class?: HTMLAttributes['class'] }>()
const model = defineModel<boolean>({ default: false })
</script>

<template>
  <!-- MD3 switch geometry (52x32 track), Antigravity monochrome colours. -->
  <SwitchRoot
    :id="props.id"
    data-slot="switch"
    :disabled="props.disabled"
    :model-value="model"
    :class="
      cn(
        'peer group relative inline-flex h-8 w-[52px] shrink-0 items-center rounded-full border-2 transition-colors duration-150 ease-out-quad',
        'data-[state=checked]:border-primary data-[state=checked]:bg-primary',
        'data-[state=unchecked]:border-outline data-[state=unchecked]:bg-surface-container-highest',
        'disabled:cursor-not-allowed disabled:opacity-40',
        props.class,
      )
    "
    @update:model-value="(v: boolean) => (model = v)"
  >
    <SwitchThumb
      class="pointer-events-none block rounded-full shadow-sm transition-all duration-300 ease-out-quint data-[state=checked]:size-6 data-[state=checked]:translate-x-[22px] data-[state=checked]:bg-on-primary data-[state=unchecked]:size-4 data-[state=unchecked]:translate-x-[6px] data-[state=unchecked]:bg-on-surface-variant group-active:size-7"
    />
  </SwitchRoot>
</template>
