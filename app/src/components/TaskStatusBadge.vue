<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { Badge } from '@/components/ui/badge'
import type { TaskStatus } from '@/lib/ipc'

defineProps<{ status: TaskStatus }>()
const { t } = useI18n()
const variant = { running: 'default', ok: 'success', cancelled: 'muted', error: 'destructive' } as const
</script>

<template>
  <Badge :variant="variant[status]">{{ t(`status.${status}`) }}</Badge>
</template>
