<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { Ban, CircleX, Info, WifiOff } from 'lucide-vue-next'
import type { FinishStatus } from '@/lib/ipc'
import { useNetStore } from '@/stores/net'

const props = defineProps<{
  status: FinishStatus | null
  error: string | null
  logs?: string[]
  /** localized heading and explanation for a known error; put its button in the `action` slot */
  title?: string
  hint?: string
}>()
const { t } = useI18n()
const net = useNetStore()

const show = computed(() => props.status === 'error' || props.status === 'cancelled')
</script>

<template>
  <div class="flex flex-col gap-2">
    <div v-if="show" role="alert" class="flex gap-4 rounded-lg bg-surface-container px-6 py-4 text-sm">
      <span class="relative mt-0.5 inline-flex shrink-0">
        <component
          :is="status === 'error' ? (net.online ? CircleX : WifiOff) : Ban"
          class="size-5 text-on-surface"
          :stroke-width="1.6"
        />
        <span
          v-if="status === 'error'"
          class="absolute -top-0.5 -right-0.5 size-2 rounded-full bg-accent-red ring-2 ring-surface-container"
          aria-hidden="true"
        />
      </span>
      <div class="min-w-0">
        <p class="font-medium">{{ title ?? (status === 'error' ? t('task.failed') : t('task.cancelled')) }}</p>
        <p v-if="hint" class="mt-1 text-on-surface-variant">{{ hint }}</p>
        <p v-if="error" class="mt-1 font-mono text-xs break-words text-on-surface-variant">{{ error }}</p>
        <p v-if="status === 'error' && !net.online && !hint" class="mt-1 text-on-surface-variant">{{ t('task.offlineHint') }}</p>
        <div v-if="$slots.action" class="mt-3"><slot name="action" /></div>
      </div>
    </div>
    <div
      v-for="(m, i) in logs"
      :key="i"
      class="flex items-start gap-3 rounded-md bg-surface-container px-4 py-3 text-sm text-on-surface-variant"
    >
      <Info class="mt-0.5 size-4 shrink-0" :stroke-width="1.6" />
      <span>{{ m }}</span>
    </div>
  </div>
</template>
