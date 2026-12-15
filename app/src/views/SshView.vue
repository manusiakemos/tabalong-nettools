<script setup lang="ts">
import { computed, nextTick, onActivated, onBeforeUnmount, onDeactivated, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { ChevronDown, FileUp, Folder, LoaderCircle, Maximize2, Minimize2, Plug, Sparkles, SquareTerminal, Unplug, X } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Textarea } from '@/components/ui/textarea'
import { Checkbox } from '@/components/ui/checkbox'
import { Label } from '@/components/ui/label'
import { NativeSelect } from '@/components/ui/native-select'
import { SegmentedButtons, type SegmentOption } from '@/components/ui/segmented'
import { Collapsible, CollapsibleContent, CollapsibleTrigger } from '@/components/ui/collapsible'
import Field from '@/components/Field.vue'
import StatGrid from '@/components/StatGrid.vue'
import TaskNotice from '@/components/TaskNotice.vue'
import ResultActions from '@/components/ResultActions.vue'
import TerminalPanel from '@/components/TerminalPanel.vue'
import HostKeyDialog from '@/components/ssh/HostKeyDialog.vue'
import SftpBrowser from '@/components/ssh/SftpBrowser.vue'
import AiChat from '@/components/ai/AiChat.vue'
import AiSheet from '@/components/ai/AiSheet.vue'
import AiRunMode from '@/components/ai/AiRunMode.vue'
import { useTask } from '@/composables/useTask'
import { useToolQuery } from '@/composables/useToolQuery'
import { useFullscreen } from '@/composables/useFullscreen'
import { useWindowClass } from '@/composables/useWindowClass'
import { SSH_CONTEXT_MAX, isRisky, terminalSafe, type AiCommandRunner, type AiContextSource, type AiMsg } from '@/lib/ai'
import { copyText, pickKeyFile, saveFile } from '@/lib/files'
import { errorMessage, fileStamp, fmtDuration, stripAnsi } from '@/lib/format'
import { intOr } from '@/lib/num'
import { buildReport } from '@/lib/report'
import { TerminalAgent } from '@/lib/termAgent'
import { sshExec, sshExecCancel, sshHostkeyReply, type HostKeyPrompt, type SshAuth, type SshAuthMethod, type SshSecret } from '@/lib/ipc'
import { useSshStore } from '@/stores/ssh'
import { useUiStore } from '@/stores/ui'
import { useAiStore } from '@/stores/ai'
import { useSettingsStore } from '@/stores/settings'

const { t } = useI18n()
const ui = useUiStore()
const ssh = useSshStore()
const task = useTask('ssh')

// ---------- form ----------

const host = ref('')
const port = ref<number | string>(22)
const username = ref('')
const method = ref<SshAuthMethod>('password')
const password = ref('')
const privateKey = ref('')
const passphrase = ref('')
const credentialId = ref('')
const timeoutMs = ref(10000)
const keepaliveSec = ref(30)
const advancedOpen = ref(false)
const saveCredential = ref(false)
const credentialLabel = ref('')

const portNum = computed(() => intOr(port.value, 22, 1, 65535))
const selectedCredential = computed(() => ssh.credentials.find((c) => c.id === credentialId.value) ?? null)

const methodOptions = computed<SegmentOption<SshAuthMethod>[]>(() => [
  { value: 'password', label: t('ssh.auth.password') },
  { value: 'key', label: t('ssh.auth.key') },
  { value: 'saved', label: t('ssh.auth.saved') },
])

const effectiveUser = computed(() => username.value.trim() || (method.value === 'saved' ? selectedCredential.value?.username ?? '' : ''))
const hasSecret = computed(() =>
  method.value === 'password'
    ? password.value.length > 0
    : method.value === 'key'
      ? privateKey.value.trim().length > 0
      : !!selectedCredential.value,
)
const canConnect = computed(() => host.value.trim().length > 0 && effectiveUser.value.length > 0 && hasSecret.value)
const canSaveCredential = computed(() => ssh.keychain === true && method.value !== 'saved')

// Picking a saved credential fills an empty username.
watch(selectedCredential, (c) => {
  if (c && !username.value.trim()) username.value = c.username
})

onMounted(() => void ssh.loadCredentials())
onActivated(() => {
  void ssh.loadCredentials()
  if (tab.value === 'terminal') terminal.value?.refit()
})

async function chooseKeyFile() {
  try {
    const text = await pickKeyFile()
    if (text !== null) privateKey.value = text
  } catch (e) {
    ui.toast(`${t('ssh.keyFileFailed')}: ${errorMessage(e)}`, 'error')
  }
}

/** Drop typed secrets from the UI. Reconnecting needs them again (or a saved credential). */
function clearSecrets() {
  password.value = ''
  privateKey.value = ''
  passphrase.value = ''
}

// ---------- session ----------

const terminal = ref<InstanceType<typeof TerminalPanel> | null>(null)
const tab = ref<'terminal' | 'files'>('terminal')
const connected = ref(false)
const connectedOnce = ref(false)
const hostKeyPrompt = ref<HostKeyPrompt | null>(null)
/** credential to save once the login succeeded */
let pendingSave: { label: string; username: string; secret: SshSecret; kind: 'password' | 'key' } | null = null
const encoder = new TextEncoder()
const decoder = new TextDecoder()
let transcript = ''

watch(tab, (v) => {
  if (v === 'terminal') void nextTick(() => terminal.value?.refit())
})

// ---------- fullscreen ----------

const fullscreen = useFullscreen()
fullscreen.bindShortcut(() => task.running)

// The session view covers the window; the terminal refits through its ResizeObserver.
watch(
  () => task.running,
  (running) => {
    if (!running) fullscreen.exit()
  },
)
watch(fullscreen.active, () => {
  if (tab.value === 'terminal') void nextTick(() => terminal.value?.focus())
})

// ---------- AI assistant ----------

const ai = useAiStore()
const { expanded } = useWindowClass()
const aiOpen = ref(false)
/** chat history for this session, kept while the panel or sheet is closed */
const aiHistory = reactive<AiMsg[]>([])
/** a run still finishing in a closed panel blocks new questions */
const aiSession = reactive({ busy: false })
/** bumped (throttled) when output or the selection changes, so the context chips update */
const aiTick = ref(0)
let aiTickTimer = 0

function bumpAiTick() {
  if (!aiOpen.value || aiTickTimer) return
  aiTickTimer = window.setTimeout(() => {
    aiTickTimer = 0
    aiTick.value++
  }, 800)
}

const aiContexts = computed<AiContextSource[]>(() => [
  {
    id: 'selection',
    label: t('ai.ctxSelection'),
    get: () => (aiTick.value, terminal.value?.selection() ?? ''),
    max: SSH_CONTEXT_MAX,
    once: true,
  },
  {
    id: 'output',
    label: t('ai.ctxOutput'),
    // the end of the transcript only: stripping the whole log on every update is wasteful
    get: () => (aiTick.value, stripAnsi(transcript.slice(-SSH_CONTEXT_MAX * 2))),
    max: SSH_CONTEXT_MAX,
    fromEnd: true,
    // may hold secrets printed on screen: sent with one question, then the user opts in again
    once: true,
  },
])

watch(aiOpen, (o) => {
  if (o) aiTick.value++
})

const settings = useSettingsStore()

/**
 * Types AI commands into this terminal and reads their output from the
 * stream (lib/termAgent.ts). Every output chunk goes through its filter.
 */
const termAgent = new TerminalAgent({
  send: (data) => {
    if (task.running) void task.input(encoder.encode(data)).catch((e) => ui.toast(errorMessage(e), 'error'))
  },
  snapshot: () => terminal.value?.snapshot() ?? null,
  hookNotice: (hooked) => (hooked ? t('ai.term.hookOn') : t('ai.term.hookOff')),
})
termAgent.flush = (bytes) => showOutput(bytes)

/** Output that reaches the screen (and the transcript used as AI context and log). */
function showOutput(bytes: Uint8Array) {
  if (!bytes.length) return
  terminal.value?.write(bytes)
  transcript += decoder.decode(bytes, { stream: true })
  bumpAiTick()
}

function requireSession() {
  if (!task.running || !connected.value) throw new Error(t('ai.tool.notConnected'))
}

/** Default: the command is typed into this terminal, where the user watches it. */
const terminalRunner: AiCommandRunner = {
  kind: 'terminal',
  prepare: async (execId, onState) => {
    requireSession()
    await termAgent.prepare(execId, onState)
  },
  autoAllowed: () => termAgent.autoAllowed(),
  warning: () => (termAgent.isUnsure() ? t('ai.tool.unsurePrompt') : null),
  run: async (command, execId, opts) => {
    requireSession()
    tab.value = 'terminal'
    return termAgent.run(execId, command, opts)
  },
  cancel: (execId) => termAgent.cancel(execId),
}

/** Alternative: a separate exec channel of this connection, not shown in the terminal. */
const execRunner: AiCommandRunner = {
  kind: 'exec',
  run: async (command, execId) => {
    requireSession()
    return sshExec(task.taskId!, execId, command)
  },
  cancel: (execId) => void sshExecCancel(execId).catch(() => {}),
}

const aiRunMode = computed({
  get: () => settings.values.aiSshMode,
  set: (v: 'terminal' | 'exec') => void settings.set('aiSshMode', v).catch((e) => ui.toast(errorMessage(e), 'error')),
})
const aiRunner = computed(() => (aiRunMode.value === 'exec' ? execRunner : terminalRunner))

// ---------- AI panel width (drag the left edge) ----------

const AI_WIDTH_KEY = 'nettools.aiPanelWidth'
const AI_WIDTH_DEFAULT = 352
const AI_WIDTH_MIN = 280
/** the terminal keeps at least this much room */
const TERMINAL_MIN = 360
const aiRow = ref<HTMLElement | null>(null)
const aiWidth = ref(readAiWidth())

function readAiWidth() {
  const v = Number(localStorage.getItem(AI_WIDTH_KEY))
  return Number.isFinite(v) && v >= AI_WIDTH_MIN ? v : AI_WIDTH_DEFAULT
}

function aiMaxWidth() {
  return Math.max(AI_WIDTH_MIN, (aiRow.value?.clientWidth ?? 1200) - TERMINAL_MIN)
}

function setAiWidth(v: number) {
  aiWidth.value = Math.round(Math.min(aiMaxWidth(), Math.max(AI_WIDTH_MIN, v)))
}

function saveAiWidth() {
  localStorage.setItem(AI_WIDTH_KEY, String(aiWidth.value))
}

/** ends a drag in progress (also when the panel goes away mid-drag) */
let endAiResize: (() => void) | null = null

function startAiResize(e: PointerEvent) {
  if (e.button !== 0) return
  e.preventDefault()
  endAiResize?.()
  const handle = e.currentTarget as HTMLElement
  handle.setPointerCapture(e.pointerId)
  const startX = e.clientX
  // the rendered width: the stored one may be larger than the window allows now
  const startWidth = handle.parentElement?.getBoundingClientRect().width ?? aiWidth.value
  document.body.style.userSelect = 'none'
  document.body.style.cursor = 'col-resize'
  const move = (ev: PointerEvent) => setAiWidth(startWidth + startX - ev.clientX)
  const end = () => {
    handle.removeEventListener('pointermove', move)
    handle.removeEventListener('pointerup', end)
    handle.removeEventListener('pointercancel', end)
    document.body.style.userSelect = ''
    document.body.style.cursor = ''
    endAiResize = null
    saveAiWidth()
  }
  handle.addEventListener('pointermove', move)
  handle.addEventListener('pointerup', end)
  handle.addEventListener('pointercancel', end)
  endAiResize = end
}

onBeforeUnmount(() => endAiResize?.())
onDeactivated(() => endAiResize?.())

function onAiResizeKey(e: KeyboardEvent) {
  const step = e.shiftKey ? 64 : 16
  if (e.key === 'ArrowLeft') setAiWidth(aiWidth.value + step)
  else if (e.key === 'ArrowRight') setAiWidth(aiWidth.value - step)
  else if (e.key === 'Home') setAiWidth(AI_WIDTH_MIN)
  else if (e.key === 'End') setAiWidth(aiMaxWidth())
  else return
  e.preventDefault()
  saveAiWidth()
}

function resetAiWidth() {
  setAiWidth(AI_WIDTH_DEFAULT)
  saveAiWidth()
}

const aiSuggestions = computed(() => [t('ai.sshSuggest1'), t('ai.sshSuggest2'), t('ai.sshSuggest3')])

watch(
  () => task.running,
  (running) => {
    if (running) return
    aiOpen.value = false
    aiHistory.splice(0)
    termAgent.reset()
    endAiResize?.()
  },
)

/** Types a suggested command into the terminal; Enter stays with the user. */
async function insertCommand(raw: string) {
  const cmd = terminalSafe(raw)
  if (!task.running || !connected.value || !cmd) return
  const multi = cmd.includes('\n')
  // Without bracketed paste every line but the last would run at once: copy instead.
  if (multi && !terminal.value?.bracketedPaste()) {
    await copyText(cmd)
    ui.toast(t('ai.multiCopied'))
    return
  }
  const risky = isRisky(cmd)
  if (multi || risky) {
    const ok = await ui.confirm({
      title: risky ? t('ai.riskyTitle') : t('ai.multiTitle'),
      description: risky ? t('ai.riskyBody') : t('ai.multiBody'),
      code: cmd,
      confirmLabel: t('ai.insert'),
      destructive: risky,
    })
    if (!ok) return
  }
  tab.value = 'terminal'
  if (!expanded.value) aiOpen.value = false
  await nextTick()
  terminal.value?.paste(cmd)
}

/** Esc leaves fullscreen from the Files tab; in the terminal it belongs to the remote program. */
function onEscape(e: KeyboardEvent) {
  if (!fullscreen.active.value || tab.value !== 'files' || e.defaultPrevented) return
  if (document.querySelector('[role="dialog"]')) return
  fullscreen.exit()
}

function onData(data: string) {
  if (!task.running) return
  termAgent.userInput(data)
  void task.input(encoder.encode(data)).catch((e) => ui.toast(errorMessage(e), 'error'))
}

function onResize(cols: number, rows: number) {
  void task.resize(cols, rows).catch(() => {})
}

function buildAuth(): SshAuth {
  if (method.value === 'password') return { method: 'password', password: password.value }
  if (method.value === 'key') {
    const auth: SshAuth = { method: 'key', privateKey: privateKey.value }
    if (passphrase.value) auth.passphrase = passphrase.value
    return auth
  }
  return { method: 'saved', credentialId: credentialId.value }
}

function toggleConnect() {
  if (task.running) {
    void task.stop()
    return
  }
  if (canConnect.value) connect()
}

function connect() {
  const tm = terminal.value
  if (!tm) return
  const h = host.value.trim()
  const p = portNum.value
  const user = effectiveUser.value
  const target = `${user}@${h}:${p}`

  pendingSave = null
  if (saveCredential.value && canSaveCredential.value) {
    const secret: SshSecret =
      method.value === 'password'
        ? { password: password.value }
        : passphrase.value
          ? { privateKey: privateKey.value, passphrase: passphrase.value }
          : { privateKey: privateKey.value }
    pendingSave = {
      label: credentialLabel.value.trim() || `${user}@${h}`,
      username: user,
      secret,
      kind: method.value === 'password' ? 'password' : 'key',
    }
  }

  transcript = ''
  connected.value = false
  connectedOnce.value = true
  tab.value = 'terminal'
  tm.reset()
  termAgent.reset()
  const { cols, rows } = tm.size()
  tm.info(t('ssh.connecting', { target }))

  void task
    .start(
      target,
      {
        host: h,
        port: p,
        username: user,
        auth: buildAuth(),
        timeoutMs: intOr(timeoutMs.value, 10000, 1000),
        cols,
        rows,
        keepaliveSec: intOr(keepaliveSec.value, 30, 0, 3600),
      },
      {
        onLog: (message) => tm.info(message),
        onHostKey: (prompt) => (hostKeyPrompt.value = prompt),
        onConnected: (version) => {
          clearSecrets()
          connected.value = true
          hostKeyPrompt.value = null
          if (version) tm.info(version)
          tm.focus()
          void storePendingCredential()
        },
        onOutput: (bytes) => showOutput(termAgent.filter(bytes)),
        onFinished: (f) => {
          clearSecrets()
          connected.value = false
          hostKeyPrompt.value = null
          pendingSave = null
          if (f.error) tm.error(f.error)
          tm.info(`\r\n[${t('ssh.closed')}]`)
        },
      },
    )
    .then(() => {
      if (task.status === 'error' && task.error && !task.taskId) {
        // task_start itself was rejected: no finished event will follow
        clearSecrets()
        pendingSave = null
        tm.error(task.error)
      }
    })
}

async function storePendingCredential() {
  const p = pendingSave
  pendingSave = null
  if (!p) return
  try {
    const saved = await ssh.saveCredential(
      { id: '', label: p.label, username: p.username, kind: p.kind, createdAt: 0 },
      p.secret,
    )
    saveCredential.value = false
    credentialLabel.value = ''
    // Next time: use the keychain instead of re-typing the secret.
    credentialId.value = saved.id
    method.value = 'saved'
    ui.toast(t('ssh.credentialSaved'), 'success')
  } catch (e) {
    ui.toast(`${t('ssh.credentialSaveFailed')}: ${errorMessage(e)}`, 'error')
  }
}

async function replyHostKey(accept: boolean, remember: boolean) {
  const id = task.taskId
  // Answer exactly the key that was shown; the backend rejects any other.
  const fingerprint = hostKeyPrompt.value?.fingerprint
  hostKeyPrompt.value = null
  if (!id || !fingerprint) return
  if (!accept) terminal.value?.info(t('ssh.hostKeyRejected'))
  try {
    await sshHostkeyReply(id, fingerprint, accept, remember)
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

// ---------- results ----------

const logText = () => stripAnsi(transcript)

async function saveLog() {
  try {
    const header = `Tabalong NetTools - SSH ${task.target}\n${new Date(task.startedAt ?? Date.now()).toISOString()}\n\n`
    const path = await saveFile(`ssh-${fileStamp()}`, 'txt', header + logText())
    if (path) ui.toast(t('common.exported', { path }), 'success')
  } catch (e) {
    ui.toast(`${t('export.failed')}: ${errorMessage(e)}`, 'error')
  }
}

const report = () =>
  buildReport({
    kind: 'ssh',
    target: task.target,
    startedAt: task.startedAt,
    status: task.status,
    error: task.error,
    items: [],
    summary: task.summary,
    text: logText(),
  })

const stats = computed(() => {
  const s = task.summary
  if (!s) return []
  return [
    { label: t('ssh.server'), value: `${s.ip}:${s.port}`, ip: s.ip },
    { label: t('ssh.username'), value: s.username },
    { label: t('ssh.authMethod'), value: t(`ssh.auth.${s.authMethod}`) },
    { label: t('telnet.bytesIn'), value: String(s.bytesIn) },
    { label: t('telnet.bytesOut'), value: String(s.bytesOut) },
    { label: t('telnet.duration'), value: fmtDuration(s.durationMs) },
  ]
})

// ---------- route query ----------

useToolQuery('ssh', {
  onPrefill(h, p, extra) {
    if (h) host.value = h
    if (p) port.value = p
    if (extra.user) username.value = extra.user
    if (extra.credentialId) {
      credentialId.value = extra.credentialId
      method.value = 'saved'
    }
  },
  onRerun(params) {
    // Secrets are never stored; only the method and credential id come back.
    host.value = params.host
    port.value = params.port
    username.value = params.username
    timeoutMs.value = params.timeoutMs
    keepaliveSec.value = params.keepaliveSec
    method.value = params.auth.method
    password.value = ''
    privateKey.value = ''
    passphrase.value = ''
    credentialId.value = params.auth.credentialId ?? ''
    // A saved credential needs no typing: connect right away like other tools.
    if (params.auth.method === 'saved' && params.auth.credentialId) void nextTick(() => toggleConnect())
  },
})

/** Covers the whole window, above the nav rail and top bar; dialogs (z-50) stay on top. */
const fullscreenClass =
  'fixed inset-0 z-40 overflow-y-auto overscroll-contain bg-surface pt-[max(0.5rem,env(safe-area-inset-top))] pr-[max(0.5rem,env(safe-area-inset-right))] pb-[max(0.5rem,env(safe-area-inset-bottom))] pl-[max(0.5rem,env(safe-area-inset-left))] medium:gap-2'

const tabBtn = (active: boolean) =>
  active ? 'bg-surface text-on-surface shadow-sm' : 'text-on-surface-variant hover:bg-state-hover hover:text-on-surface'
</script>

<template>
  <div
    class="flex flex-col gap-3"
    :class="fullscreen.active.value ? fullscreenClass : 'mx-auto h-full w-full max-w-5xl p-4 medium:p-6'"
    @keydown.esc="onEscape"
  >
    <!-- Connected: condensed bar -->
    <section
      v-if="task.running"
      class="flex flex-wrap items-center gap-3 rounded-lg bg-surface-container"
      :class="fullscreen.active.value ? 'px-3 py-2' : 'px-4 py-3 medium:px-6'"
    >
      <span class="size-2 shrink-0 rounded-full" :class="connected ? 'bg-accent-green' : 'bg-accent-yellow'" aria-hidden="true" />
      <span class="min-w-0 flex-1 truncate font-mono text-sm">{{ task.target }}</span>
      <!-- Antigravity `.tabs` -->
      <div role="tablist" class="inline-flex gap-1 rounded-full border border-outline-variant bg-secondary p-1">
        <button
          type="button"
          role="tab"
          :aria-selected="tab === 'terminal'"
          class="inline-flex min-h-9 items-center gap-1.5 rounded-full px-3 text-sm transition-[background-color,color,box-shadow] duration-300 ease-out-quint"
          :class="tabBtn(tab === 'terminal')"
          @click="tab = 'terminal'"
        >
          <SquareTerminal class="size-4" />
          {{ t('ssh.tabTerminal') }}
        </button>
        <button
          type="button"
          role="tab"
          :aria-selected="tab === 'files'"
          :disabled="!connected"
          class="inline-flex min-h-9 items-center gap-1.5 rounded-full px-3 text-sm transition-[background-color,color,box-shadow] duration-300 ease-out-quint disabled:opacity-40"
          :class="tabBtn(tab === 'files')"
          @click="tab = 'files'"
        >
          <Folder class="size-4" />
          {{ t('ssh.tabFiles') }}
        </button>
      </div>
      <Button
        v-if="ai.ready"
        size="icon-sm"
        :variant="aiOpen ? 'default' : 'ghost'"
        :aria-pressed="aiOpen"
        :disabled="!connected"
        :title="t('ai.sshAssistant')"
        :aria-label="t('ai.sshAssistant')"
        @click="aiOpen = !aiOpen"
      >
        <Sparkles />
      </Button>
      <Button
        size="icon-sm"
        variant="ghost"
        :aria-pressed="fullscreen.active.value"
        :title="`${fullscreen.active.value ? t('ssh.exitFullscreen') : t('ssh.fullscreen')} (${fullscreen.shortcut})`"
        :aria-label="fullscreen.active.value ? t('ssh.exitFullscreen') : t('ssh.fullscreen')"
        @click="fullscreen.toggle"
      >
        <Minimize2 v-if="fullscreen.active.value" />
        <Maximize2 v-else />
      </Button>
      <Button size="sm" :disabled="task.stopping" @click="toggleConnect">
        <LoaderCircle v-if="task.stopping" class="animate-spin" />
        <Unplug v-else />
        {{ t('ssh.disconnect') }}
      </Button>
    </section>

    <!-- Idle: connection form -->
    <form v-else class="flex flex-col gap-4 rounded-lg bg-surface-container p-4 medium:p-6" novalidate @submit.prevent="toggleConnect">
      <div class="grid grid-cols-[1fr_6rem] gap-4 medium:grid-cols-[2fr_6rem_1.2fr]">
        <Field :label="t('target.host')" for="ssh-host" class="col-span-1">
          <Input
            id="ssh-host"
            v-model="host"
            class="font-mono"
            :placeholder="t('target.hostPlaceholder')"
            autocapitalize="off"
            autocorrect="off"
            spellcheck="false"
            inputmode="url"
          />
        </Field>
        <Field :label="t('target.port')" for="ssh-port">
          <Input id="ssh-port" v-model="port" class="font-mono" type="number" min="1" max="65535" inputmode="numeric" />
        </Field>
        <Field :label="t('ssh.username')" for="ssh-user" class="col-span-2 medium:col-span-1">
          <Input
            id="ssh-user"
            v-model="username"
            class="font-mono"
            :placeholder="selectedCredential?.username || t('ssh.usernamePlaceholder')"
            autocapitalize="off"
            autocorrect="off"
            spellcheck="false"
            autocomplete="username"
          />
        </Field>
      </div>

      <Field :label="t('ssh.authMethod')">
        <SegmentedButtons v-model="method" :options="methodOptions" :label="t('ssh.authMethod')" class="w-full medium:w-auto medium:self-start" />
      </Field>

      <!-- Password -->
      <Field v-if="method === 'password'" :label="t('ssh.password')" for="ssh-pass">
        <Input id="ssh-pass" v-model="password" type="password" autocomplete="current-password" autocapitalize="off" />
      </Field>

      <!-- Private key -->
      <template v-else-if="method === 'key'">
        <Field :label="t('ssh.privateKey')" for="ssh-key" :hint="t('ssh.privateKeyHint')">
          <Textarea
            id="ssh-key"
            v-model="privateKey"
            rows="4"
            class="font-mono text-xs medium:text-xs"
            :placeholder="t('ssh.privateKeyPlaceholder')"
            autocapitalize="off"
            autocorrect="off"
            spellcheck="false"
          />
        </Field>
        <div class="flex flex-col gap-4 medium:flex-row medium:items-start">
          <Button type="button" variant="secondary" class="medium:mt-[1.8125rem]" @click="chooseKeyFile">
            <FileUp />
            {{ t('ssh.pickKeyFile') }}
          </Button>
          <Field :label="t('ssh.passphrase')" for="ssh-passphrase" :hint="t('ssh.passphraseHint')" class="flex-1">
            <Input id="ssh-passphrase" v-model="passphrase" type="password" autocomplete="off" />
          </Field>
        </div>
      </template>

      <!-- Saved credential -->
      <Field v-else :label="t('ssh.credential')" for="ssh-cred" :hint="ssh.credentials.length ? undefined : t('ssh.noCredentials')">
        <NativeSelect id="ssh-cred" v-model="credentialId" :disabled="!ssh.credentials.length">
          <option value="" disabled>{{ t('ssh.credentialNone') }}</option>
          <option v-for="c in ssh.credentials" :key="c.id" :value="c.id">
            {{ c.label }} ({{ c.username }}, {{ t(`ssh.auth.${c.kind}`) }})
          </option>
        </NativeSelect>
      </Field>

      <!-- Save to keychain -->
      <div v-if="canSaveCredential" class="flex flex-col gap-3 rounded-md bg-surface px-4 py-3">
        <div class="flex items-start gap-3">
          <Checkbox id="ssh-save" v-model="saveCredential" class="mt-0.5" />
          <div class="flex flex-col gap-0.5">
            <Label for="ssh-save">{{ t('ssh.saveCredential') }}</Label>
            <span class="text-xs text-on-surface-variant">{{ t('ssh.saveCredentialHint') }}</span>
          </div>
        </div>
        <Field v-if="saveCredential" :label="t('ssh.credentialLabel')" for="ssh-label">
          <Input id="ssh-label" v-model="credentialLabel" :placeholder="effectiveUser && host ? `${effectiveUser}@${host.trim()}` : ''" />
        </Field>
      </div>
      <p v-else-if="ssh.keychain === false && method !== 'saved'" class="px-1 text-xs text-on-surface-variant">
        {{ t('ssh.keychainUnavailable') }}
      </p>

      <div class="flex flex-col-reverse gap-3 medium:flex-row medium:items-center">
        <Collapsible v-model:open="advancedOpen" class="flex-1">
          <CollapsibleTrigger
            type="button"
            class="state-layer -ml-3 inline-flex min-h-11 items-center gap-1.5 rounded-full px-3 text-sm text-on-surface-variant hover:text-on-surface medium:min-h-9"
          >
            <ChevronDown class="size-4 transition-transform duration-300 ease-out-quint" :class="advancedOpen ? '' : '-rotate-90'" />
            {{ t('common.advanced') }}
          </CollapsibleTrigger>
          <CollapsibleContent class="overflow-hidden data-[state=closed]:animate-collapsible-up data-[state=open]:animate-collapsible-down">
            <div class="grid grid-cols-1 gap-4 border-t border-outline-variant pt-4 min-[420px]:grid-cols-2">
              <Field :label="t('ssh.timeout')" for="ssh-timeout">
                <Input id="ssh-timeout" v-model.number="timeoutMs" class="font-mono" type="number" min="1000" step="1000" inputmode="numeric" />
              </Field>
              <Field :label="t('ssh.keepalive')" for="ssh-keepalive" :hint="t('ssh.keepaliveHint')">
                <Input id="ssh-keepalive" v-model.number="keepaliveSec" class="font-mono" type="number" min="0" max="3600" inputmode="numeric" />
              </Field>
            </div>
          </CollapsibleContent>
        </Collapsible>
        <Button type="submit" class="medium:min-w-36 medium:self-start" :disabled="!canConnect">
          <Plug />
          {{ t('ssh.connect') }}
        </Button>
      </div>
    </form>

    <TaskNotice v-if="task.status === 'error'" :status="task.status" :error="task.error" />

    <div ref="aiRow" class="flex min-h-0 flex-1 gap-3">
      <div class="flex min-h-0 min-w-0 flex-1 flex-col gap-3">
        <!-- Terminal stays mounted while the Files tab is shown -->
        <div v-show="tab === 'terminal' || !task.running" class="flex min-h-0 flex-1 flex-col">
          <TerminalPanel
            ref="terminal"
            :active="task.running && connected"
            :label="task.running ? task.target : t('ssh.idle')"
            :can-save-log="connectedOnce"
            :idle-text="t('ssh.idle')"
            @data="onData"
            @resize="onResize"
            @save-log="saveLog"
            @selection-change="bumpAiTick"
          />
        </div>
        <SftpBrowser v-if="task.running" v-show="tab === 'files'" :task-id="task.taskId" :active="connected" />
      </div>

      <!-- AI assistant: side panel on wide windows (kept mounted so a running answer survives tab switches) -->
      <aside
        v-if="ai.ready && task.running && expanded"
        v-show="aiOpen"
        class="relative flex max-w-[calc(100%-22.5rem)] min-w-[17.5rem] shrink-0 flex-col gap-3 rounded-lg bg-surface-container p-4"
        :style="{ width: `${aiWidth}px` }"
        :aria-label="t('ai.sshAssistant')"
      >
        <!-- Drag (or arrow keys) to resize; double-click resets -->
        <div
          role="separator"
          aria-orientation="vertical"
          tabindex="0"
          :aria-label="t('ai.resize')"
          :aria-valuenow="aiWidth"
          :aria-valuemin="AI_WIDTH_MIN"
          :aria-valuemax="aiMaxWidth()"
          :title="t('ai.resize')"
          class="group absolute inset-y-0 -left-3 z-10 flex w-3 cursor-col-resize touch-none items-center justify-center rounded-full outline-none"
          @pointerdown="startAiResize"
          @keydown="onAiResizeKey"
          @dblclick="resetAiWidth"
        >
          <span
            class="h-12 w-1 rounded-full bg-outline-variant transition-colors group-hover:bg-on-surface-variant group-focus-visible:bg-primary group-active:bg-primary"
          />
        </div>
        <div class="flex items-center gap-2">
          <Sparkles class="size-4 shrink-0" :stroke-width="1.7" />
          <span class="min-w-0 flex-1 truncate text-sm font-medium">{{ t('ai.sshAssistant') }}</span>
          <AiRunMode v-model="aiRunMode" :disabled="aiSession.busy" />
          <button
            type="button"
            class="state-layer tap inline-flex items-center justify-center rounded-full text-on-surface-variant medium:min-h-9 medium:min-w-9"
            :aria-label="t('common.close')"
            @click="aiOpen = false"
          >
            <X class="size-4" />
          </button>
        </div>
        <AiChat
          mode="ssh"
          :host="task.target"
          :contexts="aiContexts"
          :suggestions="aiSuggestions"
          :history="aiHistory"
          :runner="aiRunner"
          :session="aiSession"
          can-insert
          @insert="insertCommand"
        />
      </aside>
    </div>
    <AiSheet
      v-if="ai.ready && task.running && !expanded"
      v-model:open="aiOpen"
      :title="t('ai.sshAssistant')"
      :description="task.target"
      mode="ssh"
      :host="task.target"
      :contexts="aiContexts"
      :suggestions="aiSuggestions"
      :history="aiHistory"
      :runner="aiRunner"
      :session="aiSession"
      can-insert
      @insert="insertCommand"
    >
      <template #actions>
        <AiRunMode v-model="aiRunMode" :disabled="aiSession.busy" />
      </template>
    </AiSheet>

    <StatGrid v-if="stats.length && !task.running" :stats="stats" :title="t('task.summary')" />
    <ResultActions
      v-if="task.status && !task.running"
      :report="report"
      file-base="ssh"
      :disabled="task.running"
      :save-host="host.trim() || null"
      :save-port="portNum"
    />

    <HostKeyDialog :prompt="hostKeyPrompt" @reply="replyHostKey" />
  </div>
</template>
