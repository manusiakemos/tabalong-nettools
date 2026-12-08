<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { Ban, CircleX, Info, WifiOff } from 'lucide-vue-next'
import type { FinishStatus } from '@/lib/ipc'
import { useNetStore } from '@/stores/net'

const props = defineProps<{ status: FinishStatus | null; error: string | null; logs?: string[] }>()
const { t } = useI18n()
const net = useNetStore()

const show = computed(() => props.status === 'error' || props.status === 'cancelled')
</script>

<template>
  <div class="flex flex-col gap-2">
    <div
      v-if="show"
      role="alert"
      class="flex gap-3 rounded-lg border px-4 py-3 text-sm"
      :class="status === 'error' ? 'border-destructive/30 bg-destructive/5' : 'border-border bg-muted/50'"
    >
      <component
        :is="status === 'error' ? (net.online ? CircleX : WifiOff) : Ban"
        class="mt-0.5 size-4 shrink-0"
        :class="status === 'error' ? 'text-destructive' : 'text-muted-foreground'"
      />
      <div class="min-w-0">
        <p class="font-medium">{{ status === 'error' ? t('task.failed') : t('task.cancelled') }}</p>
        <p v-if="error" class="mt-0.5 font-mono text-xs break-words text-muted-foreground">{{ error }}</p>
        <p v-if="status === 'error' && !net.online" class="mt-1 text-muted-foreground">{{ t('task.offlineHint') }}</p>
      </div>
    </div>
    <div
      v-for="(m, i) in logs"
      :key="i"
      class="flex items-start gap-2 rounded-md bg-accent/60 px-3 py-2 text-xs text-accent-foreground"
    >
      <Info class="mt-px size-3.5 shrink-0" />
      <span>{{ m }}</span>
    </div>
  </div>
</template>
