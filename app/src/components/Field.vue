<script setup lang="ts">
import { Label } from '@/components/ui/label'

defineProps<{ label: string; for?: string; hint?: string; error?: string | null }>()
</script>

<template>
  <div class="flex min-w-0 flex-col gap-2">
    <Label :for="$props.for">{{ label }}</Label>
    <slot />
    <p v-if="error" class="px-5 text-xs text-error">{{ error }}</p>
    <p v-else-if="hint" class="px-5 text-xs text-on-surface-variant">{{ hint }}</p>
  </div>
</template>
