<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { cachedCountry, countryName, countryOf, flagEmoji, ipFlagsEnabled, isWindows } from '@/lib/geo'
import { useSettingsStore } from '@/stores/settings'

const props = defineProps<{ ip?: string | null }>()
const { locale } = useI18n()
const settings = useSettingsStore()

const cc = ref<string | null>(cachedCountry(props.ip))
let token = 0

watch(
  [() => props.ip, () => settings.values.ipFlags],
  async ([ip]) => {
    const mine = ++token
    if (!ipFlagsEnabled()) {
      cc.value = null
      return
    }
    cc.value = cachedCountry(ip)
    const result = await countryOf(ip)
    if (mine === token) cc.value = result
  },
  { immediate: true },
)

const label = computed(() => (cc.value ? `${countryName(cc.value, locale.value)} (${cc.value})` : ''))
const asBadge = isWindows()
</script>

<template>
  <span
    v-if="cc"
    role="img"
    :aria-label="label"
    :title="label"
    class="ml-1.5 inline-flex shrink-0 items-center align-[-0.1em] leading-none select-none"
  >
    <span
      v-if="asBadge"
      class="rounded-[3px] border border-border bg-muted px-1 py-px font-mono text-[0.625rem] leading-none font-medium text-muted-foreground"
    >
      {{ cc }}
    </span>
    <span v-else class="text-[1.05em] leading-none" aria-hidden="true">{{ flagEmoji(cc) }}</span>
  </span>
</template>
