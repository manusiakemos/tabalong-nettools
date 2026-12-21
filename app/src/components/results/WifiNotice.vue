<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import TaskNotice from '../TaskNotice.vue'
import { Button } from '@/components/ui/button'
import { wifiOpenSettings, type FinishStatus } from '@/lib/ipc'
import { errorMessage } from '@/lib/format'
import { isAndroid } from '@/lib/platform'
import { wifiError } from '@/lib/wifi'
import { useUiStore } from '@/stores/ui'

/** TaskNotice with a plain explanation and a settings button for the Wi-Fi error codes. */
const props = defineProps<{ status: FinishStatus | null; error: string | null; logs?: string[] }>()
const { t } = useI18n()
const ui = useUiStore()

const known = computed(() => (props.status === 'error' ? wifiError(props.error) : null))
/** The backend detail is hidden for known codes, so the explanation has to say what to switch on. */
const hint = computed(() => {
  if (!known.value) return undefined
  const body = t(`wifi.err.${known.value.key}.body`)
  return known.value.key === 'locationPermission' && isAndroid() ? `${body} ${t('wifi.err.locationPermission.android')}` : body
})
/** Monitoring can repeat a note every round; show each one once. */
const uniqueLogs = computed(() => [...new Set(props.logs ?? [])])

async function openSettings(page: 'location' | 'app') {
  try {
    await wifiOpenSettings(page)
  } catch (e) {
    ui.toast(`${t('wifi.openSettingsFailed')}: ${errorMessage(e)}`, 'error')
  }
}
</script>

<template>
  <TaskNotice
    :status="status"
    :error="known ? null : error"
    :logs="uniqueLogs"
    :title="known ? t(`wifi.err.${known.key}.title`) : undefined"
    :hint="hint"
  >
    <template v-if="known?.page" #action>
      <Button size="sm" variant="outline" @click="openSettings(known.page)">{{ t('wifi.openSettings') }}</Button>
    </template>
  </TaskNotice>
</template>
