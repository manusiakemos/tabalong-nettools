<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { getVersion } from '@tauri-apps/api/app'
import { platform } from '@tauri-apps/plugin-os'
import { FileText, LoaderCircle, Monitor, Moon, Plus, RefreshCw, Server as ServerIcon, ShieldCheck, Sun, X } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { SegmentedButtons, type SegmentOption } from '@/components/ui/segmented'
import { Switch } from '@/components/ui/switch'
import { Label } from '@/components/ui/label'
import Field from '@/components/Field.vue'
import SshSettings from '@/components/ssh/SshSettings.vue'
import AiSettings from '@/components/ai/AiSettings.vue'
import ListItem from '@/components/ListItem.vue'
import AppMark from '@/components/AppMark.vue'
import { LOCALES, type Locale } from '@/i18n'
import { isTauri } from '@/lib/ipc'
import { isIp } from '@/lib/net'
import { intOr } from '@/lib/num'
import { errorMessage, fmtRelative } from '@/lib/format'
import { useSettingsStore, type Settings, type Theme } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'
import { useUpdaterStore } from '@/stores/updater'

const { t } = useI18n()
const settings = useSettingsStore()
const ui = useUiStore()
const updater = useUpdaterStore()

const version = ref('0.1.0')
const os = ref('')
const newResolver = ref('')
const resolverError = ref<string | null>(null)

onMounted(async () => {
  if (!isTauri()) return
  try {
    version.value = await getVersion()
    os.value = platform()
  } catch {
    /* ignore */
  }
})

const themeOptions = computed<SegmentOption<Theme>[]>(() => [
  { value: 'system', icon: Monitor, label: t('settings.themeSystem') },
  { value: 'light', icon: Sun, label: t('settings.themeLight') },
  { value: 'dark', icon: Moon, label: t('settings.themeDark') },
])

async function update<K extends keyof Settings>(key: K, value: Settings[K]) {
  try {
    await settings.set(key, value)
  } catch (e) {
    ui.toast(`${t('settings.saveFailed')}: ${errorMessage(e)}`, 'error')
  }
}

function updateNumber(key: 'portscanConcurrency' | 'lanscanConcurrency' | 'retentionDays' | 'retentionMax', ev: Event, min: number, max: number) {
  const input = ev.target as HTMLInputElement
  const v = intOr(input.value, settings.values[key], min, max)
  input.value = String(v)
  if (v !== settings.values[key]) void update(key, v)
}

async function addResolver() {
  const ip = newResolver.value.trim()
  if (!isIp(ip)) {
    resolverError.value = t('settings.resolverInvalid')
    return
  }
  resolverError.value = null
  try {
    await settings.addCustomResolver(ip)
    newResolver.value = ''
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

const section = 'overflow-hidden rounded-lg bg-surface-container'
const heading = 'section-label mb-2 px-2'
const row = 'flex flex-col gap-3 border-b border-outline-variant px-5 py-5 last:border-b-0 medium:px-6'
</script>

<template>
  <div class="mx-auto flex w-full max-w-3xl flex-col gap-6 p-4 medium:p-6">
    <section>
      <h2 :class="heading">{{ t('settings.appearance') }}</h2>
      <div :class="section">
        <div :class="row">
          <span class="text-sm font-medium">{{ t('settings.theme') }}</span>
          <SegmentedButtons
            :model-value="settings.values.theme"
            :options="themeOptions"
            :label="t('settings.theme')"
            class="w-full medium:w-auto [&_button]:min-h-10"
            @update:model-value="(v: Theme) => update('theme', v)"
          />
        </div>
        <div :class="row">
          <Field :label="t('settings.language')" for="set-locale">
            <NativeSelect
              id="set-locale"
              :model-value="settings.values.locale"
              @update:model-value="(v) => update('locale', v as Locale)"
            >
              <option v-for="l in LOCALES" :key="l.value" :value="l.value">{{ l.label }}</option>
            </NativeSelect>
          </Field>
        </div>
      </div>
    </section>

    <section>
      <h2 :class="heading">{{ t('settings.network') }}</h2>
      <div :class="section">
        <div :class="row">
          <Field :label="t('settings.dnsResolver')" for="set-dns">
            <NativeSelect
              id="set-dns"
              :model-value="settings.values.dnsResolver"
              @update:model-value="(v) => update('dnsResolver', String(v))"
            >
              <option value="system">{{ t('dns.resolverSystem') }}</option>
              <option value="cloudflare">{{ t('dns.resolverCloudflare') }}</option>
              <option value="google">{{ t('dns.resolverGoogle') }}</option>
              <option v-for="r in settings.values.customResolvers" :key="r" :value="r">{{ r }}</option>
            </NativeSelect>
          </Field>
        </div>
        <div :class="row">
          <span class="text-sm font-medium">{{ t('settings.customResolvers') }}</span>
          <ul v-if="settings.values.customResolvers.length" class="flex flex-wrap gap-2">
            <li
              v-for="r in settings.values.customResolvers"
              :key="r"
              class="flex h-8 items-center gap-1 rounded-full border border-outline bg-surface pl-3.5 font-mono text-sm"
            >
              {{ r }}
              <button
                type="button"
                class="state-layer tap -my-2 inline-flex items-center justify-center rounded-full text-on-surface-variant hover:text-on-surface medium:min-h-8 medium:min-w-8"
                :aria-label="`${t('common.delete')} ${r}`"
                @click="settings.removeCustomResolver(r)"
              >
                <X class="size-3.5" />
              </button>
            </li>
          </ul>
          <p v-else class="text-sm text-on-surface-variant">{{ t('settings.noCustomResolvers') }}</p>
          <form class="flex items-start gap-2" @submit.prevent="addResolver">
            <Field :label="t('dns.customResolver')" for="set-newres" class="flex-1" :error="resolverError">
              <Input
                id="set-newres"
                v-model="newResolver"
                class="font-mono"
                :placeholder="t('dns.customPlaceholder')"
                inputmode="url"
                autocapitalize="off"
                autocorrect="off"
                spellcheck="false"
              />
            </Field>
            <Button type="submit" variant="outline" class="mt-[1.8125rem]" :disabled="!newResolver.trim()">
              <Plus />
              {{ t('common.add') }}
            </Button>
          </form>
        </div>
        <div :class="row">
          <div class="grid grid-cols-2 gap-3">
            <Field :label="t('settings.portscanConcurrency')" for="set-psc">
              <Input
                id="set-psc"
                :model-value="settings.values.portscanConcurrency"
                type="number"
                min="1"
                max="2000"
                inputmode="numeric"
                class="font-mono"
                @change="updateNumber('portscanConcurrency', $event, 1, 2000)"
              />
            </Field>
            <Field :label="t('settings.lanscanConcurrency')" for="set-lsc">
              <Input
                id="set-lsc"
                :model-value="settings.values.lanscanConcurrency"
                type="number"
                min="1"
                max="50"
                inputmode="numeric"
                class="font-mono"
                @change="updateNumber('lanscanConcurrency', $event, 1, 50)"
              />
            </Field>
          </div>
          <p class="text-xs text-on-surface-variant">{{ t('settings.concurrencyHint') }}</p>
        </div>
        <div :class="row">
          <div class="flex items-center justify-between gap-4">
            <Label for="set-ipflags" class="text-sm font-medium">{{ t('settings.ipFlags') }}</Label>
            <Switch
              id="set-ipflags"
              :model-value="settings.values.ipFlags"
              @update:model-value="(v: boolean) => update('ipFlags', v)"
            />
          </div>
          <p class="text-xs text-on-surface-variant">{{ t('settings.ipFlagsHint') }}</p>
        </div>
      </div>
    </section>

    <SshSettings />

    <AiSettings v-if="isTauri()" />

    <section>
      <h2 :class="heading">{{ t('settings.history') }}</h2>
      <div :class="section">
        <div :class="row">
          <div class="grid grid-cols-2 gap-3">
            <Field :label="t('settings.retentionDays')" for="set-rd">
              <Input
                id="set-rd"
                :model-value="settings.values.retentionDays"
                type="number"
                min="1"
                max="3650"
                inputmode="numeric"
                class="font-mono"
                @change="updateNumber('retentionDays', $event, 1, 3650)"
              />
            </Field>
            <Field :label="t('settings.retentionMax')" for="set-rm">
              <Input
                id="set-rm"
                :model-value="settings.values.retentionMax"
                type="number"
                min="10"
                max="100000"
                inputmode="numeric"
                class="font-mono"
                @change="updateNumber('retentionMax', $event, 10, 100000)"
              />
            </Field>
          </div>
          <p class="text-xs text-on-surface-variant">{{ t('settings.retentionHint') }}</p>
        </div>
      </div>
    </section>

    <section>
      <h2 :class="heading">{{ t('settings.data') }}</h2>
      <div :class="section">
        <ListItem
          to="/servers"
          :icon="ServerIcon"
          :headline="t('settings.openServers')"
          :supporting="t('settings.dataHint')"
          chevron
          class="medium:px-6 [&_.truncate]:whitespace-normal"
        />
      </div>
    </section>

    <section>
      <h2 :class="heading">{{ t('settings.about') }}</h2>
      <div :class="section">
        <div :class="row">
          <div class="flex items-center gap-3">
            <AppMark :size="44" />
            <div>
              <p class="font-medium">{{ t('app.name') }}</p>
              <p class="font-mono text-xs text-on-surface-variant">
                {{ t('settings.version', { v: version }) }}<template v-if="os"> - {{ os }}</template>
              </p>
            </div>
          </div>
          <p class="text-sm text-on-surface-variant">{{ t('settings.aboutBody') }}</p>
        </div>
        <div v-if="updater.supported" :class="row">
          <div class="flex items-center justify-between gap-4">
            <Label for="set-autoupdate" class="text-sm font-medium">{{ t('update.auto') }}</Label>
            <Switch
              id="set-autoupdate"
              :model-value="settings.values.autoUpdate"
              @update:model-value="(v: boolean) => update('autoUpdate', v)"
            />
          </div>
          <p class="text-xs text-on-surface-variant">{{ t('update.autoHint') }}</p>
          <div class="flex flex-wrap items-center gap-3">
            <Button variant="outline" size="sm" :disabled="updater.busy" @click="updater.checkNow(true)">
              <LoaderCircle v-if="updater.status === 'checking'" class="animate-spin" />
              <RefreshCw v-else />
              {{ t('update.checkNow') }}
            </Button>
            <span v-if="updater.lastChecked" class="text-xs text-on-surface-variant">
              {{ t('update.lastChecked', { when: fmtRelative(updater.lastChecked) }) }}
            </span>
          </div>
        </div>
        <div :class="row">
          <span class="flex items-center gap-2 text-sm font-medium">
            <ShieldCheck class="size-[18px]" :stroke-width="1.7" />
            {{ t('settings.privacy') }}
          </span>
          <p class="text-sm leading-relaxed text-on-surface-variant">{{ t('settings.privacyBody') }}</p>
        </div>
        <ListItem as="button" :icon="FileText" :headline="t('settings.terms')" chevron class="medium:px-6" @click="ui.termsOpen = true" />
      </div>
    </section>
  </div>
</template>
