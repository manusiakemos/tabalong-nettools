<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { MapPin } from 'lucide-vue-next'
import { Input } from '@/components/ui/input'
import EmptyState from '@/components/EmptyState.vue'
import Field from '@/components/Field.vue'
import ToolPage from '@/components/ToolPage.vue'
import IpinfoNotice from '@/components/results/IpinfoNotice.vue'
import IpinfoResults from '@/components/results/IpinfoResults.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { isPublicIp } from '@/lib/geo'
import { isIp } from '@/lib/net'

const { t } = useI18n()
const task = useTask('ipinfo')
const query = ref('')
const q = computed(() => query.value.trim())
/** The backend checks this again, also for host names that resolve to private addresses. */
const isPrivate = computed(() => isIp(q.value) && !isPublicIp(q.value))

function start() {
  if (isPrivate.value) return
  void task.start(q.value || t('ipinfo.mine'), { query: q.value })
}

useToolQuery('ipinfo', {
  onPrefill(h) {
    if (h) query.value = h
  },
  onRerun(params) {
    query.value = params.query
    start()
  },
})
</script>

<template>
  <ToolPage
    :task="task"
    :can-start="!isPrivate"
    :start-label="q ? t('ipinfo.locate') : t('ipinfo.showMine')"
    :save-host="task.params?.query || null"
    @start="start"
  >
    <template #target>
      <Field
        :label="t('ipinfo.query')"
        for="ipinfo-q"
        class="flex-1"
        :hint="t('ipinfo.queryHint')"
        :error="isPrivate ? t('ipinfo.err.notPublic.body') : null"
      >
        <Input
          id="ipinfo-q"
          v-model="query"
          class="font-mono"
          :placeholder="t('target.whoisPlaceholder')"
          autocapitalize="off"
          autocorrect="off"
          spellcheck="false"
          inputmode="url"
          enterkeyhint="go"
          :disabled="task.running"
        />
      </Field>
    </template>
    <template #task-notice>
      <IpinfoNotice :status="task.status" :error="task.error" :logs="task.logs" />
    </template>

    <div v-if="!task.items.length && !task.running && !task.status" class="rounded-lg bg-surface-container">
      <EmptyState :icon="MapPin" :title="t('ipinfo.idleTitle')" :hint="t('ipinfo.idleHint')" />
    </div>
    <IpinfoResults v-else :items="task.items" :summary="task.summary" />
  </ToolPage>
</template>
