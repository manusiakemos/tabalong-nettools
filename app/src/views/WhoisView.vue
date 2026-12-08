<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Input } from '@/components/ui/input'
import Field from '@/components/Field.vue'
import ToolPage from '@/components/ToolPage.vue'
import WhoisResults from '@/components/results/WhoisResults.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'

const { t } = useI18n()
const task = useTask('whois')
const query = ref('')
const port = ref<number | null>(null)
const canStart = computed(() => query.value.trim().length > 0)

function start() {
  const q = query.value.trim()
  if (!q) return
  void task.start(q, { query: q })
}

useToolQuery('whois', {
  onPrefill(h, p) {
    if (h) query.value = h
    port.value = p
  },
  onRerun(params) {
    query.value = params.query
    start()
  },
})
</script>

<template>
  <ToolPage :task="task" :can-start="canStart" :save-host="task.target || null" :save-port="port" @start="start">
    <template #target>
      <Field :label="t('whois.query')" for="whois-q" class="flex-1">
        <Input
          id="whois-q"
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
    <WhoisResults :items="task.items" :summary="task.summary" :query="task.target" />
  </ToolPage>
</template>
