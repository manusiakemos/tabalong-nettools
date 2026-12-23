<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import TaskNotice from '../TaskNotice.vue'
import type { FinishStatus } from '@/lib/ipc'
import { ipinfoError } from '@/lib/ipinfo'

/** TaskNotice with a plain explanation for the IP lookup error codes. */
const props = defineProps<{ status: FinishStatus | null; error: string | null; logs?: string[] }>()
const { t } = useI18n()
const known = computed(() => (props.status === 'error' ? ipinfoError(props.error) : null))
</script>

<template>
  <TaskNotice
    :status="status"
    :error="known ? null : error"
    :logs="logs"
    :title="known ? t(`ipinfo.err.${known}.title`) : undefined"
    :hint="known ? t(`ipinfo.err.${known}.body`) : undefined"
  />
</template>
