<script setup lang="ts">
import IpFlag from './IpFlag.vue'

export interface Stat {
  label: string
  value: string
  tone?: 'default' | 'good' | 'warn' | 'bad'
  /** When set, a country flag for this IP is shown after the value. */
  ip?: string | null
}
defineProps<{ stats: Stat[]; title?: string }>()
</script>

<template>
  <section class="rounded-lg border bg-card">
    <h3 v-if="title" class="border-b px-4 py-2.5 text-xs font-semibold tracking-wide text-muted-foreground uppercase">
      {{ title }}
    </h3>
    <dl class="grid grid-cols-2 gap-px overflow-hidden rounded-b-lg bg-border sm:grid-cols-3 lg:grid-cols-[repeat(auto-fit,minmax(8.5rem,1fr))]">
      <div v-for="s in stats" :key="s.label" class="flex min-w-0 flex-col gap-0.5 bg-card px-4 py-3">
        <dt class="truncate text-xs text-muted-foreground">{{ s.label }}</dt>
        <dd
          class="flex min-w-0 items-center font-mono text-base font-medium tabular"
          :class="{
            'text-success': s.tone === 'good',
            'text-warning': s.tone === 'warn',
            'text-destructive': s.tone === 'bad',
          }"
          :title="s.value"
        >
          <span class="truncate">{{ s.value }}</span>
          <IpFlag v-if="s.ip" :ip="s.ip" />
        </dd>
      </div>
    </dl>
  </section>
</template>
