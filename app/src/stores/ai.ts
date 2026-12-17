import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import { Channel } from '@tauri-apps/api/core'
import { i18n } from '@/i18n'
import {
  aiCancel,
  aiChat,
  aiKeyDelete,
  aiKeyHas,
  aiKeySet,
  isTauri,
  keychainAvailable,
  type AiChatMessage,
  type AiEvent,
  type AiKind,
  type AiProvider,
  type AiToolCall,
  type AiToolSpec,
} from '@/lib/ipc'
import { isIpv4, parseIpv6 } from '@/lib/net'
import { useSettingsStore } from './settings'
import { useUiStore } from './ui'

export interface AiPreset {
  id: string
  label: string
  kind: AiKind
  baseUrl: string
  /** shown as the model placeholder */
  modelHint: string
  keyRequired: boolean
}

/** Starting points for a new provider; every field stays editable. */
export const AI_PRESETS: AiPreset[] = [
  { id: 'openai', label: 'OpenAI', kind: 'openai', baseUrl: 'https://api.openai.com/v1', modelHint: 'gpt-…', keyRequired: true },
  { id: 'anthropic', label: 'Anthropic', kind: 'anthropic', baseUrl: 'https://api.anthropic.com/v1', modelHint: 'claude-…', keyRequired: true },
  {
    id: 'gemini',
    label: 'Google Gemini',
    kind: 'gemini',
    baseUrl: 'https://generativelanguage.googleapis.com/v1beta',
    modelHint: 'gemini-…',
    keyRequired: true,
  },
  { id: 'openrouter', label: 'OpenRouter', kind: 'openai', baseUrl: 'https://openrouter.ai/api/v1', modelHint: 'vendor/model', keyRequired: true },
  { id: 'grok', label: 'Grok (xAI)', kind: 'openai', baseUrl: 'https://api.x.ai/v1', modelHint: 'grok-…', keyRequired: true },
  { id: 'groq', label: 'Groq', kind: 'openai', baseUrl: 'https://api.groq.com/openai/v1', modelHint: 'llama-…', keyRequired: true },
  { id: 'deepseek', label: 'DeepSeek', kind: 'openai', baseUrl: 'https://api.deepseek.com/v1', modelHint: 'deepseek-…', keyRequired: true },
  { id: 'ollama', label: 'Ollama', kind: 'openai', baseUrl: 'http://localhost:11434/v1', modelHint: 'llama3.2', keyRequired: false },
  { id: 'lmstudio', label: 'LM Studio', kind: 'openai', baseUrl: 'http://localhost:1234/v1', modelHint: 'local-model', keyRequired: false },
  // Self-hosted routers: on a phone, replace localhost with the computer's LAN address.
  { id: '9router', label: '9Router', kind: 'openai', baseUrl: 'http://localhost:20128/v1', modelHint: 'provider/model', keyRequired: false },
  { id: 'omniroute', label: 'OmniRoute', kind: 'openai', baseUrl: 'http://localhost:20128/v1', modelHint: 'provider/model', keyRequired: false },
  { id: 'custom', label: 'OpenAI-compatible', kind: 'openai', baseUrl: 'https://', modelHint: 'model', keyRequired: false },
]

/** scheme://host:port, as the backend binds keys to it */
export function originOf(url: string): string {
  try {
    return new URL(url.trim()).origin
  } catch {
    return url
  }
}

function isLocalIpv4([a, b]: number[]): boolean {
  return (
    a === 127 ||
    a === 10 ||
    (a === 172 && b >= 16 && b <= 31) ||
    (a === 192 && b === 168) ||
    (a === 169 && b === 254) ||
    (a === 100 && b >= 64 && b <= 127)
  )
}

/**
 * How the backend treats the host of an http:// base URL (null for other
 * schemes): 'local' (loopback, private, link-local, 100.64/10) needs nothing,
 * 'remote' IP literals need `allowHttp`, and 'name' hosts are resolved by the
 * backend before each request, so they may need it.
 */
export function plainHttpHost(url: string): 'local' | 'remote' | 'name' | null {
  let u: URL
  try {
    u = new URL(url.trim())
  } catch {
    return null
  }
  if (u.protocol !== 'http:') return null
  const host = u.hostname.replace(/^\[|\]$/g, '').toLowerCase()
  if (host === 'localhost' || host.endsWith('.localhost')) return 'local'
  if (isIpv4(host)) return isLocalIpv4(host.split('.').map(Number)) ? 'local' : 'remote'
  const w = parseIpv6(host)
  if (!w) return 'name'
  if (w.slice(0, 5).every((x) => x === 0) && w[5] === 0xffff) {
    return isLocalIpv4([w[6] >> 8, w[6] & 0xff]) ? 'local' : 'remote'
  }
  const loopback = w.slice(0, 7).every((x) => x === 0) && w[7] === 1
  const local = loopback || (w[0] & 0xfe00) === 0xfc00 || (w[0] & 0xffc0) === 0xfe80
  return local ? 'local' : 'remote'
}

/** Start of the backend error for refused plain http (PLAIN_HTTP_ERR in src-tauri/src/ai/mod.rs). */
export const PLAIN_HTTP_REFUSED = 'use https, or http only'

/** The "allow http" choice only means something for a non-local http:// host. */
export function allowHttpApplies(url: string): boolean {
  const h = plainHttpHost(url)
  return h === 'remote' || h === 'name'
}

export function hostOf(url: string): string {
  try {
    return new URL(url).host
  } catch {
    return url
  }
}

export interface AiStream {
  /** resolves with the stop reason when the answer is complete (rejects on error) */
  done: Promise<string | null>
  cancel: () => void
}

/** BYOK AI: provider profiles (settings), keys (keychain, via the backend) and streaming chat. */
export const useAiStore = defineStore('ai', () => {
  const settings = useSettingsStore()
  const ui = useUiStore()
  const t = (key: string, named?: Record<string, unknown>) => (named ? i18n.global.t(key, named) : i18n.global.t(key))

  /** provider id -> a key is stored */
  const hasKey = ref<Record<string, boolean>>({})
  /** null until checked */
  const keychain = ref<boolean | null>(null)
  /**
   * host:port values (host names) for which the provider dialog offers "allow
   * http": refused by the backend this session, or already allowed.
   */
  const allowHttpOffered = ref<string[]>([])

  function offerAllowHttp(url: string) {
    const h = hostOf(url)
    if (!allowHttpOffered.value.includes(h)) allowHttpOffered.value = [...allowHttpOffered.value, h]
  }

  const providers = computed(() => settings.values.aiProviders)
  const active = computed(() => providers.value.find((p) => p.id === settings.values.aiActive) ?? providers.value[0] ?? null)
  /** AI is on and a provider with a model is configured */
  const ready = computed(() => isTauri() && settings.values.aiEnabled && !!active.value?.model.trim())

  async function refreshKeys() {
    if (!isTauri()) return
    if (keychain.value === null) keychain.value = await keychainAvailable().catch(() => false)
    const out: Record<string, boolean> = {}
    for (const p of providers.value) out[p.id] = await aiKeyHas(p.id, p.baseUrl).catch(() => false)
    hasKey.value = out
  }

  /** Creates or updates a profile. `key`: undefined keeps the stored key, '' removes it. */
  async function saveProvider(p: AiProvider, key?: string) {
    const isNew = !p.id
    const profile: AiProvider = {
      ...p,
      id: p.id || crypto.randomUUID(),
      label: p.label.trim() || hostOf(p.baseUrl),
      baseUrl: p.baseUrl.trim().replace(/\/+$/, ''),
      model: p.model.trim(),
    }
    profile.allowHttp = p.allowHttp === true && allowHttpApplies(profile.baseUrl)
    const old = providers.value.find((x) => x.id === profile.id)
    if (key !== undefined) {
      await aiKeySet(profile.id, key, profile.baseUrl, profile.allowHttp)
      hasKey.value = { ...hasKey.value, [profile.id]: key.trim().length > 0 }
    } else if (old && originOf(old.baseUrl) !== originOf(profile.baseUrl)) {
      // The backend would refuse the old key for the new address anyway: drop it.
      await aiKeyDelete(profile.id).catch(() => {})
      hasKey.value = { ...hasKey.value, [profile.id]: false }
    }
    const list = isNew ? [...providers.value, profile] : providers.value.map((x) => (x.id === profile.id ? profile : x))
    await settings.set('aiProviders', list)
    // A changed endpoint is a different recipient, and newly allowed plain
    // http changes what is exposed: ask again before sending.
    if (old && (hostOf(old.baseUrl) !== hostOf(profile.baseUrl) || (profile.allowHttp && !old.allowHttp))) {
      await revokeConsent(profile.id)
    }
    if (isNew && (!settings.values.aiActive || !providers.value.some((x) => x.id === settings.values.aiActive))) {
      await settings.set('aiActive', profile.id)
    }
    return profile
  }

  async function deleteProvider(id: string) {
    await aiKeyDelete(id).catch(() => {})
    await settings.set(
      'aiProviders',
      providers.value.filter((p) => p.id !== id),
    )
    await revokeConsent(id)
    const rest = { ...hasKey.value }
    delete rest[id]
    hasKey.value = rest
    if (settings.values.aiActive === id) await settings.set('aiActive', providers.value[0]?.id ?? '')
  }

  async function setActive(id: string) {
    await settings.set('aiActive', id)
  }

  async function revokeConsent(id: string) {
    if (settings.values.aiConsent.includes(id)) {
      await settings.set(
        'aiConsent',
        settings.values.aiConsent.filter((x) => x !== id),
      )
    }
  }

  /** Asks once per provider before anything is sent to it. */
  async function ensureConsent(p: AiProvider): Promise<boolean> {
    if (settings.values.aiConsent.includes(p.id)) return true
    const ok = await ui.confirm({
      title: t('ai.consentTitle', { name: p.label }),
      description: t('ai.consentBody', { host: hostOf(p.baseUrl) }) + (p.allowHttp ? ` ${t('ai.consentPlainHttp')}` : ''),
      confirmLabel: t('ai.consentAccept'),
    })
    if (ok) await settings.set('aiConsent', [...settings.values.aiConsent, p.id])
    return ok
  }

  /**
   * Streams an answer from the active provider. Asks for consent first;
   * returns null when the user declined.
   */
  async function ask(
    system: string,
    messages: AiChatMessage[],
    onDelta: (text: string) => void,
    /** the caller gave up (Stop, closed sheet) while consent or the invoke was pending */
    aborted: () => boolean = () => false,
    tools?: { specs: AiToolSpec[]; onCall: (call: AiToolCall) => void },
  ): Promise<AiStream | null> {
    const p = active.value
    if (!p) throw new Error(t('ai.noProvider'))
    if (!(await ensureConsent(p)) || aborted()) return null

    let requestId: string | null = null
    let cancelled = false
    let settle!: { resolve: (reason: string | null) => void; reject: (e: Error) => void }
    const done = new Promise<string | null>((resolve, reject) => (settle = { resolve, reject }))
    const channel = new Channel<AiEvent>()
    channel.onmessage = (ev) => {
      if (ev.type === 'delta') onDelta(ev.text)
      else if (ev.type === 'toolCall') tools?.onCall(ev.call)
      else if (ev.type === 'done') settle.resolve(ev.stopReason)
      else settle.reject(new Error(ev.message))
    }
    try {
      requestId = await aiChat(p, system, messages, channel, tools?.specs)
      if (cancelled || aborted()) void aiCancel(requestId)
    } catch (e) {
      const msg = e instanceof Error ? e.message : String(e)
      if (msg.startsWith(PLAIN_HTTP_REFUSED)) {
        offerAllowHttp(p.baseUrl)
        settle.reject(new Error(t('ai.allowHttpRequiredChat')))
      } else {
        settle.reject(e instanceof Error ? e : new Error(msg))
      }
    }
    return {
      done,
      cancel: () => {
        cancelled = true
        if (requestId) void aiCancel(requestId)
      },
    }
  }

  return {
    hasKey,
    keychain,
    allowHttpOffered,
    providers,
    active,
    ready,
    offerAllowHttp,
    refreshKeys,
    saveProvider,
    deleteProvider,
    setActive,
    ensureConsent,
    ask,
  }
})
