<script setup lang="ts">
import { useI18n } from 'vue-i18n'

defineProps<{ title: string; count?: number; shown?: number }>()
const { t } = useI18n()
</script>

<template>
  <section class="overflow-hidden rounded-lg border bg-card">
    <header class="flex min-h-11 flex-wrap items-center gap-x-3 gap-y-1 border-b px-4 py-2">
      <h3 class="text-xs font-semibold tracking-wide text-muted-foreground uppercase">{{ title }}</h3>
      <span v-if="count !== undefined" class="font-mono text-xs text-muted-foreground tabular">{{ count }}</span>
      <div class="ml-auto flex items-center gap-2"><slot name="toolbar" /></div>
    </header>
    <slot />
    <p
      v-if="shown !== undefined && count !== undefined && shown < count"
      class="border-t px-4 py-2 text-xs text-muted-foreground"
    >
      {{ t('common.showingOf', { shown, total: count }) }}
    </p>
  </section>
</template>
