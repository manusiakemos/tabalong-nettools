<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { getVersion } from '@tauri-apps/api/app'
import { platform } from '@tauri-apps/plugin-os'
import { ChevronRight, Monitor, Moon, Plus, ShieldCheck, Sun, X } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Switch } from '@/components/ui/switch'
import { Label } from '@/components/ui/label'
import Field from '@/components/Field.vue'
import { LOCALES, type Locale } from '@/i18n'
import { isTauri } from '@/lib/ipc'
import { isIp } from '@/lib/net'
import { intOr } from '@/lib/num'
import { errorMessage } from '@/lib/format'
import { useSettingsStore, type Settings, type Theme } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'

const { t } = useI18n()
const settings = useSettingsStore()
const ui = useUiStore()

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

const themes: { value: Theme; icon: typeof Sun; key: string }[] = [
  { value: 'system', icon: Monitor, key: 'settings.themeSystem' },
  { value: 'light', icon: Sun, key: 'settings.themeLight' },
  { value: 'dark', icon: Moon, key: 'settings.themeDark' },
]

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

const section = 'overflow-hidden rounded-lg border bg-card'
const heading = 'mb-2 px-1 text-xs font-semibold tracking-wide text-muted-foreground uppercase'
const row = 'flex flex-col gap-3 border-b px-4 py-4 last:border-b-0'
</script>

<template>
  <div class="mx-auto flex w-full max-w-3xl flex-col gap-6 p-4 md:p-6">
    <section>
      <h2 :class="heading">{{ t('settings.appearance') }}</h2>
      <div :class="section">
        <div :class="row">
          <span class="text-sm font-medium">{{ t('settings.theme') }}</span>
          <div class="grid grid-cols-3 gap-1 rounded-lg bg-muted p-1" role="radiogroup" :aria-label="t('settings.theme')">
            <button
              v-for="th in themes"
              :key="th.value"
              type="button"
              role="radio"
              :aria-checked="settings.values.theme === th.value"
              class="tap flex items-center justify-center gap-2 rounded-md px-2 text-sm transition-colors md:min-h-9"
              :class="settings.values.theme === th.value ? 'bg-card font-medium shadow-sm' : 'text-muted-foreground hover:text-foreground'"
              @click="update('theme', th.value)"
            >
              <component :is="th.icon" class="size-4" />
              <span class="truncate">{{ t(th.key) }}</span>
            </button>
          </div>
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
              class="flex items-center gap-1 rounded-md border bg-muted/50 pl-3 font-mono text-sm"
            >
              {{ r }}
              <button
                type="button"
                class="tap inline-flex items-center justify-center text-muted-foreground hover:text-destructive md:min-h-8 md:min-w-8"
                :aria-label="`${t('common.delete')} ${r}`"
                @click="settings.removeCustomResolver(r)"
              >
                <X class="size-3.5" />
              </button>
            </li>
          </ul>
          <p v-else class="text-sm text-muted-foreground">{{ t('settings.noCustomResolvers') }}</p>
          <form class="flex items-start gap-2" @submit.prevent="addResolver">
            <Field :label="t('dns.customResolver')" for="set-newres" class="flex-1" :error="resolverError">
              <Input
                id="set-newres"
                v-model="newResolver"
                class="font-mono"
                :placeholder="t('dns.customPlaceholder')"
                inputmode="decimal"
                autocapitalize="off"
              />
            </Field>
            <Button type="submit" variant="outline" class="mt-[1.375rem]" :disabled="!newResolver.trim()">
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
                max="1024"
                inputmode="numeric"
                class="font-mono"
                @change="updateNumber('lanscanConcurrency', $event, 1, 1024)"
              />
            </Field>
          </div>
          <p class="text-xs text-muted-foreground">{{ t('settings.concurrencyHint') }}</p>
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
          <p class="text-xs text-muted-foreground">{{ t('settings.ipFlagsHint') }}</p>
        </div>
      </div>
    </section>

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
          <p class="text-xs text-muted-foreground">{{ t('settings.retentionHint') }}</p>
        </div>
      </div>
    </section>

    <section>
      <h2 :class="heading">{{ t('settings.data') }}</h2>
      <div :class="section">
        <RouterLink to="/servers" class="flex min-h-14 items-center gap-3 px-4 py-3 hover:bg-muted/50">
          <span class="flex-1">
            <span class="block text-sm font-medium">{{ t('settings.openServers') }}</span>
            <span class="block text-xs text-muted-foreground">{{ t('settings.dataHint') }}</span>
          </span>
          <ChevronRight class="size-4 text-muted-foreground/60" />
        </RouterLink>
      </div>
    </section>

    <section>
      <h2 :class="heading">{{ t('settings.about') }}</h2>
      <div :class="section">
        <div :class="row">
          <div class="flex items-center gap-3">
            <img src="/favicon.svg" alt="" class="size-10 rounded-lg" />
            <div>
              <p class="font-semibold">{{ t('app.name') }}</p>
              <p class="font-mono text-xs text-muted-foreground">
                {{ t('settings.version', { v: version }) }}<template v-if="os"> - {{ os }}</template>
              </p>
            </div>
          </div>
          <p class="text-sm text-muted-foreground">{{ t('settings.aboutBody') }}</p>
        </div>
        <div :class="row">
          <span class="flex items-center gap-2 text-sm font-medium">
            <ShieldCheck class="size-4 text-primary" />
            {{ t('settings.privacy') }}
          </span>
          <p class="text-sm leading-relaxed text-muted-foreground">{{ t('settings.privacyBody') }}</p>
        </div>
        <button type="button" class="flex min-h-14 w-full items-center gap-3 px-4 py-3 text-left hover:bg-muted/50" @click="ui.termsOpen = true">
          <span class="flex-1 text-sm font-medium">{{ t('settings.terms') }}</span>
          <ChevronRight class="size-4 text-muted-foreground/60" />
        </button>
      </div>
    </section>
  </div>
</template>
