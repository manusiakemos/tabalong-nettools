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

const dot = { good: 'bg-accent-green', warn: 'bg-accent-yellow', bad: 'bg-accent-red' } as const
</script>

<template>
  <!-- Summary card: --surface-container, 24px radius, no border; tiles separated by --outline-variant. -->
  <section class="overflow-hidden rounded-lg bg-surface-container">
    <h3 v-if="title" class="section-label px-6 pt-5 pb-1">{{ title }}</h3>
    <dl class="grid grid-cols-2 medium:grid-cols-3 lg:grid-cols-[repeat(auto-fit,minmax(9rem,1fr))]">
      <div v-for="s in stats" :key="s.label" class="flex min-w-0 flex-col gap-1 px-6 py-4">
        <dt class="truncate text-xs text-on-surface-variant">{{ s.label }}</dt>
        <dd class="flex min-w-0 items-center gap-2 font-mono text-md tabular" :title="s.value">
          <span
            v-if="s.tone && s.tone !== 'default'"
            class="size-2 shrink-0 rounded-full"
            :class="dot[s.tone]"
            aria-hidden="true"
          />
          <span class="truncate">{{ s.value }}</span>
          <IpFlag v-if="s.ip" :ip="s.ip" class="!ml-0" />
        </dd>
      </div>
    </dl>
  </section>
</template>
