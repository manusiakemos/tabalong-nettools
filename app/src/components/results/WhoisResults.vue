<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import ResultPanel from './ResultPanel.vue'
import IpFlag from '../IpFlag.vue'
import { isIp } from '@/lib/net'
import type { WhoisItem, WhoisSummary } from '@/lib/ipc'

const props = defineProps<{ items: WhoisItem[]; summary: WhoisSummary | null; query?: string | null }>()
/** IP whois: show the queried address with its country flag. */
const queryIp = computed(() => {
  const q = props.query?.trim() ?? ''
  return isIp(q) ? q : null
})
const { t } = useI18n()

const fields = computed(() => {
  const s = props.summary
  if (!s) return []
  return [
    { label: t('whois.registrar'), value: s.registrar || '-' },
    { label: t('whois.created'), value: s.created || '-' },
    { label: t('whois.updated'), value: s.updated || '-' },
    { label: t('whois.expires'), value: s.expires || '-' },
  ]
})
</script>

<template>
  <section v-if="summary" class="rounded-lg border bg-card">
    <h3 class="border-b px-4 py-2.5 text-xs font-semibold tracking-wide text-muted-foreground uppercase">
      {{ t('task.summary') }}
    </h3>
    <dl class="grid gap-x-6 gap-y-3 px-4 py-3 sm:grid-cols-2">
      <div v-if="queryIp" class="min-w-0 sm:col-span-2">
        <dt class="text-xs text-muted-foreground">{{ t('whois.query') }}</dt>
        <dd class="flex items-center font-mono text-sm select-text">
          <span class="break-all">{{ queryIp }}</span>
          <IpFlag :ip="queryIp" />
        </dd>
      </div>
      <div v-for="f in fields" :key="f.label" class="min-w-0">
        <dt class="text-xs text-muted-foreground">{{ f.label }}</dt>
        <dd class="font-mono text-sm break-words select-text">{{ f.value }}</dd>
      </div>
      <div class="min-w-0 sm:col-span-2">
        <dt class="text-xs text-muted-foreground">{{ t('whois.nameServers') }}</dt>
        <dd class="flex flex-wrap gap-x-4 gap-y-0.5 font-mono text-sm select-text">
          <span v-for="ns in summary.nameServers" :key="ns">{{ ns }}</span>
          <span v-if="!summary.nameServers.length">-</span>
        </dd>
      </div>
      <div v-if="summary.servers.length" class="min-w-0 sm:col-span-2">
        <dt class="text-xs text-muted-foreground">{{ t('whois.servers') }}</dt>
        <dd class="font-mono text-xs break-words text-muted-foreground">{{ summary.servers.join(' > ') }}</dd>
      </div>
    </dl>
  </section>
  <ResultPanel v-for="(it, i) in items" :key="i" :title="`${t('whois.raw')} - ${it.server}`">
    <pre class="max-h-[60vh] overflow-auto px-4 py-3 font-mono text-xs leading-relaxed whitespace-pre-wrap select-text">{{ it.text }}</pre>
  </ResultPanel>
</template>
