import { defineStore } from 'pinia'
import { reactive, ref, watch } from 'vue'
import { isTauri, settingSet, settingsGet, type AiProvider } from '@/lib/ipc'
import { setLocale, type Locale } from '@/i18n'

export type Theme = 'system' | 'light' | 'dark'

export interface Settings {
  theme: Theme
  locale: Locale
  /** system | cloudflare | google | <ip> */
  dnsResolver: string
  customResolvers: string[]
  portscanConcurrency: number
  lanscanConcurrency: number
  retentionDays: number
  retentionMax: number
  acceptedTerms: boolean
  /** Look up the country of public IPs via api.country.is (default on) */
  ipFlags: boolean
  /** Desktop: check for a new version at most once a day (default on) */
  autoUpdate: boolean
  /** AI assistant (bring your own key); off until the user turns it on */
  aiEnabled: boolean
  aiProviders: AiProvider[]
  /** id of the provider in use */
  aiActive: string
  /** provider ids the user agreed to send data to */
  aiConsent: string[]
  /** SSH assistant: type commands into the terminal (default) or run them on a separate channel */
  aiSshMode: 'terminal' | 'exec'
}

export const DEFAULT_SETTINGS: Settings = {
  theme: 'system',
  locale: 'id',
  dnsResolver: 'system',
  customResolvers: [],
  portscanConcurrency: 100,
  lanscanConcurrency: 50,
  retentionDays: 30,
  retentionMax: 500,
  acceptedTerms: false,
  ipFlags: true,
  autoUpdate: true,
  aiEnabled: false,
  aiProviders: [],
  aiActive: '',
  aiConsent: [],
  aiSshMode: 'terminal',
}

const LS_KEY = 'nettools.settings.dev'

function jsonArray(v: string | undefined): unknown[] | undefined {
  if (!v) return undefined
  try {
    const arr = JSON.parse(v)
    return Array.isArray(arr) ? arr : undefined
  } catch {
    return undefined
  }
}

function isAiProvider(x: unknown): x is AiProvider {
  const p = x as AiProvider
  return (
    !!p &&
    typeof p.id === 'string' &&
    typeof p.label === 'string' &&
    (p.kind === 'openai' || p.kind === 'anthropic' || p.kind === 'gemini') &&
    typeof p.baseUrl === 'string' &&
    typeof p.model === 'string'
  )
}

function parse(raw: Record<string, string>): Partial<Settings> {
  const out: Partial<Settings> = {}
  const num = (v: string | undefined) => {
    const n = Number(v)
    return v !== undefined && v !== '' && Number.isFinite(n) && n > 0 ? n : undefined
  }
  if (raw.theme === 'system' || raw.theme === 'light' || raw.theme === 'dark') out.theme = raw.theme
  if (raw.locale === 'id' || raw.locale === 'en') out.locale = raw.locale
  if (raw.dnsResolver) out.dnsResolver = raw.dnsResolver
  if (raw.customResolvers) {
    try {
      const arr = JSON.parse(raw.customResolvers)
      if (Array.isArray(arr)) out.customResolvers = arr.filter((x) => typeof x === 'string')
    } catch {
      /* ignore malformed value */
    }
  }
  out.portscanConcurrency = num(raw.portscanConcurrency)
  out.lanscanConcurrency = num(raw.lanscanConcurrency)
  out.retentionDays = num(raw.retentionDays)
  out.retentionMax = num(raw.retentionMax)
  out.acceptedTerms = raw.acceptedTerms === '1'
  // Missing key = on; only an explicit "0" turns it off.
  out.ipFlags = raw.ipFlags !== '0'
  out.autoUpdate = raw.autoUpdate !== '0'
  out.aiEnabled = raw.aiEnabled === '1'
  out.aiProviders = jsonArray(raw.aiProviders)?.filter(isAiProvider)
  out.aiConsent = jsonArray(raw.aiConsent)?.filter((x): x is string => typeof x === 'string')
  if (raw.aiActive) out.aiActive = raw.aiActive
  if (raw.aiSshMode === 'exec' || raw.aiSshMode === 'terminal') out.aiSshMode = raw.aiSshMode
  for (const k of Object.keys(out) as (keyof Settings)[]) if (out[k] === undefined) delete out[k]
  return out
}

function serialize<K extends keyof Settings>(key: K, value: Settings[K]): string {
  if (key === 'customResolvers' || key === 'aiProviders' || key === 'aiConsent') return JSON.stringify(value)
  if (key === 'acceptedTerms' || key === 'ipFlags' || key === 'autoUpdate' || key === 'aiEnabled') return value ? '1' : '0'
  return String(value)
}

export const useSettingsStore = defineStore('settings', () => {
  const values = reactive<Settings>({ ...DEFAULT_SETTINGS, customResolvers: [], aiProviders: [], aiConsent: [] })
  const loaded = ref(false)
  const systemDark = ref(window.matchMedia('(prefers-color-scheme: dark)').matches)

  window.matchMedia('(prefers-color-scheme: dark)').addEventListener('change', (e) => {
    systemDark.value = e.matches
  })

  function applyTheme() {
    const dark = values.theme === 'dark' || (values.theme === 'system' && systemDark.value)
    const root = document.documentElement
    // Antigravity tokens switch on data-theme; drop the legacy `dark` class.
    root.dataset.theme = dark ? 'dark' : 'light'
    root.classList.remove('dark')
    root.style.colorScheme = dark ? 'dark' : 'light'
  }

  watch([() => values.theme, systemDark], applyTheme, { immediate: true })
  watch(() => values.locale, (l) => setLocale(l), { immediate: true })

  async function load() {
    let raw: Record<string, string> = {}
    try {
      raw = isTauri() ? await settingsGet() : JSON.parse(localStorage.getItem(LS_KEY) ?? '{}')
    } catch (e) {
      console.warn('settings_get failed', e)
    }
    Object.assign(values, parse(raw))
    loaded.value = true
  }

  async function set<K extends keyof Settings>(key: K, value: Settings[K]) {
    values[key] = value
    const str = serialize(key, value)
    if (isTauri()) {
      await settingSet(key, str)
    } else {
      const raw = JSON.parse(localStorage.getItem(LS_KEY) ?? '{}')
      raw[key] = str
      localStorage.setItem(LS_KEY, JSON.stringify(raw))
    }
  }

  async function addCustomResolver(ip: string) {
    const v = ip.trim()
    if (!v || values.customResolvers.includes(v)) return
    await set('customResolvers', [...values.customResolvers, v])
  }

  async function removeCustomResolver(ip: string) {
    await set(
      'customResolvers',
      values.customResolvers.filter((r) => r !== ip),
    )
    if (values.dnsResolver === ip) await set('dnsResolver', 'system')
  }

  return { values, loaded, load, set, addCustomResolver, removeCustomResolver }
})
