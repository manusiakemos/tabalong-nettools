<script setup lang="ts">
import type { Component } from 'vue'

defineProps<{ icon?: Component; title: string; hint?: string }>()
</script>

<template>
  <div class="flex flex-col items-center justify-center gap-2 px-6 py-12 text-center">
    <component :is="icon" v-if="icon" class="mb-1 size-8 text-muted-foreground/60" :stroke-width="1.5" />
    <p class="text-sm font-medium">{{ title }}</p>
    <p v-if="hint" class="max-w-sm text-sm text-muted-foreground">{{ hint }}</p>
    <slot />
  </div>
</template>
