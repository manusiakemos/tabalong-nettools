<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { Copy, FileSearch } from 'lucide-vue-next'
import IpFlag from '../IpFlag.vue'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import type { IpinfoItem, IpinfoSummary } from '@/lib/ipc'
import { copyText } from '@/lib/files'
import { errorMessage } from '@/lib/format'
import { countryName } from '@/lib/geo'
import { coordinates, networkName, regionName } from '@/lib/ipinfo'
import { useUiStore } from '@/stores/ui'

const props = defineProps<{ items: IpinfoItem[]; summary: IpinfoSummary | null }>()
const { t, locale } = useI18n()
const router = useRouter()
const ui = useUiStore()

const cards = computed(() =>
  props.items.map((it) => ({
    it,
    country: it.country ? countryName(it.country, locale.value) : null,
    fields: [
      { label: t('ipinfo.region'), value: regionName(it) },
      { label: t('ipinfo.city'), value: it.city ?? (it.country ? t('ipinfo.cityUnknown') : null) },
      { label: t('ipinfo.network'), value: networkName(it) },
      { label: t('ipinfo.hostname'), value: it.hostname },
      { label: t('ipinfo.timeZone'), value: it.timeZone },
      { label: t('ipinfo.coordinates'), value: coordinates(it) },
    ].filter((f) => f.value),
  })),
)

/** Address families without an answer; only known once the own lookup is done. */
const missing = computed(() =>
  props.summary?.own ? [4, 6].filter((v) => !props.items.some((i) => i.version === v)) : [],
)

async function copy(ip: string) {
  try {
    await copyText(ip)
    ui.toast(t('common.copied'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}
</script>

<template>
  <section v-for="c in cards" :key="c.it.ip" class="rounded-lg bg-surface-container px-6 pt-5 pb-6">
    <header class="flex flex-wrap items-center gap-x-3 gap-y-2">
      <h3 class="min-w-0 font-mono text-lg break-all select-text">{{ c.it.ip }}</h3>
      <Badge>IPv{{ c.it.version }}</Badge>
      <div class="ml-auto flex items-center gap-1">
        <Button variant="ghost" size="icon-sm" :aria-label="t('ipinfo.copyIp')" :title="t('ipinfo.copyIp')" @click="copy(c.it.ip)">
          <Copy />
        </Button>
        <Button variant="ghost" size="sm" @click="router.push({ name: 'whois', query: { host: c.it.ip } })">
          <FileSearch />
          {{ t('tools.whois.name') }}
        </Button>
      </div>
    </header>
    <dl class="mt-4 grid gap-x-8 gap-y-4 medium:grid-cols-2">
      <div v-if="c.country" class="min-w-0">
        <dt class="text-xs text-on-surface-variant">{{ t('ipinfo.country') }}</dt>
        <dd class="flex items-center text-sm select-text">
          {{ c.country }}
          <IpFlag :country="c.it.country" />
        </dd>
      </div>
      <div v-for="f in c.fields" :key="f.label" class="min-w-0">
        <dt class="text-xs text-on-surface-variant">{{ f.label }}</dt>
        <dd class="text-sm break-words select-text">{{ f.value }}</dd>
      </div>
    </dl>
    <p v-if="!c.it.found" class="mt-4 text-sm text-on-surface-variant">{{ t('ipinfo.noData') }}</p>
  </section>

  <section v-if="summary?.own" class="rounded-lg bg-surface-container px-6 pt-5 pb-6">
    <h3 class="section-label">{{ t('ipinfo.thisDevice') }}</h3>
    <dl class="mt-3 grid gap-x-8 gap-y-4 medium:grid-cols-2">
      <div v-for="v in missing" :key="v" class="min-w-0">
        <dt class="text-xs text-on-surface-variant">{{ t('ipinfo.publicIp', { v }) }}</dt>
        <dd class="text-sm">{{ t('ipinfo.notDetected') }}</dd>
      </div>
      <div v-for="l in summary.local" :key="l.name + l.ip" class="min-w-0">
        <dt class="text-xs text-on-surface-variant">{{ t('ipinfo.localIp', { name: l.name }) }}</dt>
        <dd class="font-mono text-sm break-all select-text">{{ l.ip }}</dd>
      </div>
    </dl>
  </section>

  <p v-if="items.length" class="px-6 text-xs text-on-surface-variant">{{ t('ipinfo.accuracy') }}</p>
</template>
