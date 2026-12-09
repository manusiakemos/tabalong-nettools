<script setup lang="ts">
import { useI18n } from 'vue-i18n'

defineProps<{ title: string; count?: number; shown?: number }>()
const { t } = useI18n()
</script>

<template>
  <!-- Result card: --surface-container, 24px radius, no border. -->
  <section class="overflow-hidden rounded-lg bg-surface-container">
    <header class="flex min-h-13 flex-wrap items-center gap-x-3 gap-y-1 px-6 py-2">
      <h3 class="section-label">{{ title }}</h3>
      <span
        v-if="count !== undefined"
        class="inline-flex h-6 items-center rounded-full bg-secondary px-2 font-mono text-xs text-on-surface-variant tabular"
      >
        {{ count }}
      </span>
      <div class="ml-auto flex items-center gap-3"><slot name="toolbar" /></div>
    </header>
    <div class="mx-2 mb-2 overflow-hidden rounded-md bg-surface">
      <slot />
    </div>
    <p v-if="shown !== undefined && count !== undefined && shown < count" class="px-6 pb-4 text-xs text-on-surface-variant">
      {{ t('common.showingOf', { shown, total: count }) }}
    </p>
  </section>
</template>
