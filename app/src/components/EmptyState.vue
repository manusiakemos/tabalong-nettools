<script setup lang="ts">
import type { Component } from 'vue'

defineProps<{ icon?: Component; title: string; hint?: string }>()
</script>

<template>
  <div class="flex flex-col items-center justify-center gap-2 px-6 py-14 text-center">
    <span
      v-if="icon"
      class="mb-2 inline-flex size-13 items-center justify-center rounded-full bg-surface text-on-surface shadow-sm ring-1 ring-outline-variant"
    >
      <component :is="icon" class="size-5" :stroke-width="1.6" />
    </span>
    <p class="text-base font-ui">{{ title }}</p>
    <p v-if="hint" class="max-w-sm text-sm text-on-surface-variant">{{ hint }}</p>
    <slot />
  </div>
</template>
