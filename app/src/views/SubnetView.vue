<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { Copy, Network } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Chip } from '@/components/ui/chip'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import Field from '@/components/Field.vue'
import { copyText } from '@/lib/files'
import { errorMessage, fmtCount } from '@/lib/format'
import { LANSCAN_MIN_PREFIX } from '@/lib/net'
import { describeSubnet, maxPrefix, parseSubnet, splitCount, splitSubnet, type SubnetInfo } from '@/lib/subnet'
import { useNetStore } from '@/stores/net'
import { useUiStore } from '@/stores/ui'

/** Enough for every /24 of a /16; the list is rebuilt on each keystroke. */
const MAX_SPLIT_ROWS = 256

const { t } = useI18n()
const router = useRouter()
const net = useNetStore()
const ui = useUiStore()

const input = ref('')
const parsed = computed(() => (input.value.trim() ? parseSubnet(input.value) : null))
const subnet = computed(() => (parsed.value && typeof parsed.value === 'object' ? parsed.value : null))
const error = computed(() => (typeof parsed.value === 'string' ? t(`subnet.err.${parsed.value}`) : null))
const info = computed(() => (subnet.value ? describeSubnet(subnet.value) : null))

const deviceSubnets = computed(() =>
  (net.info?.interfaces ?? []).map((i) => ({ name: i.name, cidr: `${i.ip}/${i.prefix}` })),
)

onMounted(async () => {
  await net.load(true)
  if (!input.value) input.value = deviceSubnets.value[0]?.cidr ?? ''
})

/** IPv6 subnets run to 39 digits; powers of two stay readable. */
const count = (n: bigint) => (n > 0x100000000n ? `2^${n.toString(2).length - 1}` : fmtCount(n))
const range = (s: SubnetInfo) => (s.first === s.last ? s.first : `${s.first} - ${s.last}`)
const canScan = (s: SubnetInfo) => s.version === 4 && s.prefix >= LANSCAN_MIN_PREFIX

const fields = computed(() => {
  const s = info.value
  if (!s) return []
  const v4 = s.version === 4
  return [
    { label: t('subnet.address'), value: s.address },
    { label: t('subnet.scope'), value: t(`subnet.scopes.${s.scope}`) },
    { label: t('subnet.network'), value: s.network },
    { label: t('subnet.full'), value: s.full },
    { label: t('subnet.netmask'), value: s.netmask },
    { label: t('subnet.wildcard'), value: s.wildcard },
    { label: t('subnet.broadcast'), value: v4 ? (s.broadcast ?? t('subnet.noBroadcast')) : null },
    { label: v4 ? t('subnet.hostRange') : t('subnet.addressRange'), value: range(s) },
    { label: t('subnet.usable'), value: v4 ? count(s.usable) : null },
    { label: t('subnet.total'), value: count(s.total) },
  ].filter((f): f is { label: string; value: string } => f.value !== null)
})

const chosenSplit = ref(0)
/** Falls back to halving when the chosen size does not fit the subnet entered. */
const splitPrefix = computed({
  get: () => {
    const s = subnet.value
    if (!s) return 0
    return chosenSplit.value > s.prefix && chosenSplit.value <= maxPrefix(s.version) ? chosenSplit.value : s.prefix + 1
  },
  set: (v) => (chosenSplit.value = v),
})
const splitOptions = computed(() => {
  const s = subnet.value
  if (!s) return []
  return Array.from({ length: maxPrefix(s.version) - s.prefix }, (_, i) => {
    const prefix = s.prefix + 1 + i
    return { prefix, count: count(splitCount(s, prefix)) }
  })
})
const splitRows = computed(() =>
  subnet.value && splitOptions.value.length ? splitSubnet(subnet.value, splitPrefix.value, MAX_SPLIT_ROWS) : [],
)
const splitNote = computed(() => {
  const s = subnet.value
  const row = splitRows.value[0]
  if (!s || !row) return ''
  const total = splitCount(s, splitPrefix.value)
  const each = row.version === 4 ? t('subnet.hostsEach', { n: count(row.usable) }) : t('subnet.addressesEach', { n: count(row.total) })
  return total > BigInt(splitRows.value.length)
    ? `${each} ${t('subnet.splitLimited', { shown: splitRows.value.length, total: count(total) })}`
    : each
})

async function copy(text: string) {
  try {
    await copyText(text)
    ui.toast(t('common.copied'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

function copyResult() {
  const s = info.value
  if (!s) return
  const rows = [{ label: 'CIDR', value: s.cidr }, ...fields.value]
  void copy(rows.map((r) => `${r.label}: ${r.value}`).join('\n'))
}

const openLanScan = (cidr: string) => router.push({ name: 'lanscan', query: { cidr } })
</script>

<template>
  <div class="mx-auto flex w-full max-w-5xl flex-col gap-4 p-4 medium:gap-5 medium:p-6">
    <section class="flex flex-col gap-4 rounded-lg bg-surface-container p-4 medium:p-6">
      <Field :label="t('subnet.input')" for="subnet-input" :hint="t('subnet.inputHint')" :error="error">
        <Input
          id="subnet-input"
          v-model="input"
          class="font-mono"
          placeholder="192.168.1.77/26"
          autocapitalize="off"
          autocomplete="off"
          autocorrect="off"
          spellcheck="false"
          inputmode="url"
          :aria-invalid="!!error"
        />
      </Field>
      <div v-if="deviceSubnets.length" class="flex flex-col gap-2">
        <p id="subnet-device" class="text-sm text-on-surface-variant">{{ t('subnet.device') }}</p>
        <div class="flex flex-wrap gap-x-2 gap-y-3" role="group" aria-labelledby="subnet-device">
          <Chip
            v-for="d in deviceSubnets"
            :key="d.name + d.cidr"
            mono
            class="max-w-full"
            :selected="input.trim() === d.cidr"
            @toggle="input = d.cidr"
          >
            <span class="min-w-0 truncate" :title="d.name">{{ d.name }}</span>
            <span class="shrink-0">{{ d.cidr }}</span>
          </Chip>
        </div>
      </div>
    </section>

    <section v-if="info" class="rounded-lg bg-surface-container px-6 pt-5 pb-6">
      <header class="flex flex-wrap items-center gap-x-3 gap-y-2">
        <h2 class="min-w-0 font-mono text-lg break-all select-text">{{ info.cidr }}</h2>
        <div class="flex flex-wrap items-center gap-2 medium:ml-auto">
          <Button variant="secondary" size="sm" @click="copyResult">
            <Copy />
            {{ t('common.copy') }}
          </Button>
          <Button v-if="canScan(info)" variant="secondary" size="sm" @click="openLanScan(info.cidr)">
            <Network />
            {{ t('subnet.openLanScan') }}
          </Button>
        </div>
      </header>
      <dl class="mt-4 grid gap-x-8 gap-y-4 medium:grid-cols-2">
        <div v-for="f in fields" :key="f.label" class="min-w-0">
          <dt class="text-xs text-on-surface-variant">{{ f.label }}</dt>
          <dd class="font-mono text-sm break-words tabular select-text">{{ f.value }}</dd>
        </div>
      </dl>
      <p v-if="info.version === 4 && !canScan(info)" class="mt-4 text-xs text-on-surface-variant">
        {{ t('subnet.tooLargeToScan', { prefix: LANSCAN_MIN_PREFIX }) }}
      </p>
    </section>

    <section v-if="splitRows.length" class="overflow-hidden rounded-lg bg-surface-container">
      <div class="flex flex-col gap-4 border-b border-outline-variant p-4 medium:flex-row medium:items-end medium:p-6">
        <Field :label="t('subnet.split')" for="subnet-split" class="flex-1">
          <NativeSelect id="subnet-split" v-model="splitPrefix">
            <option v-for="o in splitOptions" :key="o.prefix" :value="o.prefix">
              {{ t('subnet.splitOption', { prefix: o.prefix, n: o.count }) }}
            </option>
          </NativeSelect>
        </Field>
        <Button variant="secondary" @click="copy(splitRows.map((r) => r.cidr).join('\n'))">
          <Copy />
          {{ t('subnet.copyList') }}
        </Button>
      </div>
      <p class="border-b border-outline-variant px-6 py-3 text-xs text-on-surface-variant">{{ splitNote }}</p>
      <ul class="max-h-[60vh] overflow-auto">
        <li
          v-for="r in splitRows"
          :key="r.cidr"
          class="flex items-center gap-1 border-b border-outline-variant py-1.5 pr-3 pl-6 last:border-b-0"
        >
          <div class="flex min-w-0 flex-1 flex-col font-mono tabular select-text">
            <span class="text-sm font-medium break-all">{{ r.cidr }}</span>
            <span class="text-xs break-words text-on-surface-variant">{{ range(r) }}</span>
          </div>
          <Button
            variant="ghost"
            size="icon-sm"
            :title="t('subnet.copyCidr', { cidr: r.cidr })"
            :aria-label="t('subnet.copyCidr', { cidr: r.cidr })"
            @click="copy(r.cidr)"
          >
            <Copy />
          </Button>
          <Button
            v-if="canScan(r)"
            variant="ghost"
            size="icon-sm"
            :title="t('subnet.openCidr', { cidr: r.cidr })"
            :aria-label="t('subnet.openCidr', { cidr: r.cidr })"
            @click="openLanScan(r.cidr)"
          >
            <Network />
          </Button>
        </li>
      </ul>
    </section>
  </div>
</template>
