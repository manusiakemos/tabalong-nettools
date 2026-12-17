<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Eraser, Paperclip, SendHorizontal, Settings2, Sparkles, Square } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import { Chip } from '@/components/ui/chip'
import EmptyState from '@/components/EmptyState.vue'
import AiMessage from './AiMessage.vue'
import AiToolCard from './AiToolCard.vue'
import AiAgentCard from './AiAgentCard.vue'
import { usesHistoryExpansion } from '@/lib/termAgent'
import {
  HIDDEN_CHARS_ERROR,
  RUN_COMMAND,
  hasHiddenChars,
  head,
  isCutShort,
  isReadOnly,
  isRisky,
  runCommandTool,
  systemPrompt,
  tail,
  terminalSafe,
  toolResultText,
  withContext,
  type AiAgent,
  type AiCommandRunner,
  type AiContextSource,
  type AiMode,
  type AiMsg,
  type AiToolRun,
} from '@/lib/ai'
import { errorMessage } from '@/lib/format'
import type { AiChatMessage, AiToolCall } from '@/lib/ipc'
import { useAiStore, type AiStream } from '@/stores/ai'

/**
 * Chat with the active BYOK provider. History lives in memory only and is
 * gone when the screen closes. Nothing is sent before the user asks, and the
 * first send to a provider asks for consent (ai store).
 */
const props = defineProps<{
  mode: AiMode
  host?: string
  contexts?: AiContextSource[]
  /** asked right away when the chat opens (e.g. "explain this result") */
  autoPrompt?: string
  suggestions?: string[]
  /** text above the suggestions of an empty chat */
  intro?: string
  canInsert?: boolean
  /** parent-owned history (mutated in place) to keep the chat across open/close */
  history?: AiMsg[]
  /** lets the model run commands (SSH session); read-only ones run without asking */
  runner?: AiCommandRunner
  /** other tools, run by the owning screen (DevOps: server list and commands on saved servers) */
  agent?: AiAgent
  /**
   * Shared with `history`: a run that is still finishing in a previous chat
   * instance (side panel swapped for the sheet) keeps this one from sending.
   */
  session?: { busy: boolean }
}>()
const emit = defineEmits<{ insert: [command: string] }>()

const { t } = useI18n()
const ai = useAiStore()

/** messages sent per request (the backend starts the window at a user turn) */
const MAX_HISTORY = 80
/** model turns per question before the agent stops and reports */
const MAX_ROUNDS = 15

const messages: AiMsg[] = props.history ?? reactive<AiMsg[]>([])
const input = ref('')
const session = props.session ?? reactive({ busy: false })
const busy = computed({
  get: () => session.busy,
  set: (v: boolean) => (session.busy = v),
})
const on = reactive<Record<string, boolean>>({})
const scroller = ref<HTMLElement | null>(null)
let current: AiStream | null = null
/** Stop was pressed (or the chat closed) before the request id was known */
let aborted = false
/** approvals waiting for the user, by tool call id */
const approvals = new Map<string, (ok: boolean) => void>()
/** exec id of the command running now */
let runningExec: string | null = null

watch(
  () => props.contexts,
  (list) => {
    for (const c of list ?? []) if (!(c.id in on)) on[c.id] = c.defaultOn ?? true
  },
  { immediate: true },
)

const available = computed(() => (props.contexts ?? []).filter((c) => c.get().trim().length > 0))

function scrollDown() {
  void nextTick(() => scroller.value?.scrollTo({ top: scroller.value.scrollHeight }))
}

async function send(text?: string) {
  const question = (text ?? input.value).trim()
  if (!question || busy.value || !ai.ready) return
  let content = question
  const attached: string[] = []
  /** `once` contexts switched off by this send, restored if the question is dropped */
  const consumed: string[] = []
  for (const c of available.value) {
    if (!on[c.id]) continue
    const raw = c.get()
    const part = c.fromEnd ? tail(raw, c.max) : head(raw, c.max)
    content = withContext(content, c.label, part.text, part.cut)
    attached.push(c.label)
    if (c.once) {
      on[c.id] = false
      consumed.push(c.id)
    }
  }
  input.value = ''
  aborted = false
  messages.push({ role: 'user', content, display: question, attached })
  busy.value = true
  scrollDown()

  let answer: AiMsg | null = null
  try {
    for (let round = 0; ; round++) {
      answer = reactive<AiMsg>({ role: 'assistant', content: '', display: '', attached: [], tools: [] })
      const msg = answer
      messages.push(msg)
      scrollDown()
      current = await ai.ask(
        systemPrompt(props.mode, { host: props.host, runner: props.runner?.kind, agent: props.agent?.context?.() }),
        history(),
        (delta) => {
          msg.content += delta
          scrollDown()
        },
        () => aborted,
        toolsFor(msg),
      )
      if (!current) {
        messages.pop()
        if (round === 0) {
          // consent declined or stopped before sending: drop the question
          messages.pop()
          for (const id of consumed) on[id] = true
          if (!aborted) input.value = question
        }
        return
      }
      const reason = await current.done
      current = null
      const runs = msg.tools ?? []
      if (!runs.length || !(props.runner || props.agent)) {
        if (reason === 'cancelled') msg.notice = t('ai.stopped')
        else if (isCutShort(reason)) msg.notice = t('ai.cutShort', { reason })
        else if (!msg.content.trim()) msg.notice = t('ai.emptyAnswer')
        break
      }
      // Every call gets a result, even when stopped, so the history stays valid.
      for (const run of runs) {
        await execute(run)
        messages.push({ role: 'tool', content: toolResultText(run), display: '', attached: [], toolCallId: run.call.id, toolName: run.call.name })
        scrollDown()
      }
      if (aborted) {
        msg.notice = t('ai.stopped')
        break
      }
      if (round + 1 >= MAX_ROUNDS) {
        msg.notice = t('ai.maxRounds', { n: MAX_ROUNDS })
        break
      }
    }
  } catch (e) {
    if (answer) {
      answer.error = errorMessage(e)
      for (const r of answer.tools ?? []) if (r.status === 'queued' || r.status === 'waiting') r.status = 'cancelled'
    }
  } finally {
    current = null
    busy.value = false
    scrollDown()
  }
}

/**
 * The conversation as the model sees it (failed answers left out). The
 * window starts at a user turn, never between a tool call and its result,
 * and always keeps the latest question.
 */
function history(): AiChatMessage[] {
  const kept = messages.filter((m) => m.role !== 'assistant' || (!m.error && (m.content.trim() || m.tools?.length)))
  let start = Math.max(0, kept.length - MAX_HISTORY)
  while (start > 0 && kept[start].role !== 'user') start--
  return kept
    .slice(start)
    .map((m) => {
      if (m.role === 'tool') return { role: 'tool', content: m.content, toolCallId: m.toolCallId, name: m.toolName }
      if (m.role === 'assistant' && m.tools?.length) return { role: 'assistant', content: m.content, toolCalls: m.tools.map((r) => r.call) }
      return { role: m.role, content: m.content }
    })
}

/** The tools the model may call in this chat, and where their calls go. */
function toolsFor(msg: AiMsg) {
  if (props.runner) {
    return { specs: [runCommandTool(props.runner.kind)], onCall: (call: AiToolCall) => msg.tools!.push(newRun(call)) }
  }
  const agent = props.agent
  if (agent) return { specs: agent.specs(), onCall: (call: AiToolCall) => msg.tools!.push(agent.describe(call)) }
  return undefined
}

function newRun(call: AiToolCall): AiToolRun {
  const command = typeof call.arguments.command === 'string' ? call.arguments.command.trim() : ''
  const reason = typeof call.arguments.reason === 'string' ? call.arguments.reason.trim() : ''
  const auto = call.name === RUN_COMMAND && !!command && isReadOnly(command) && !isRisky(command)
  return { call, command, reason, auto, status: 'queued' }
}

/** Shows the approval buttons on a card and waits; false = denied (or stopped). */
async function approve(run: AiToolRun): Promise<boolean> {
  if (aborted) {
    run.status = 'cancelled'
    return false
  }
  run.status = 'pending'
  scrollDown()
  const ok = await new Promise<boolean>((resolve) => approvals.set(run.call.id, resolve))
  approvals.delete(run.call.id)
  if (!ok) run.status = aborted ? 'cancelled' : 'denied'
  return ok
}

/** Runs one tool call: read-only commands right away, others after the user approves. */
async function execute(run: AiToolRun) {
  const agent = props.agent
  if (agent && !props.runner) {
    if (aborted) {
      run.status = 'cancelled'
      return
    }
    try {
      await agent.execute(run, { approve: () => approve(run), aborted: () => aborted, changed: scrollDown })
    } catch (e) {
      run.status = 'error'
      run.error = errorMessage(e)
    }
    return
  }
  const runner = props.runner
  if (aborted || !runner) {
    run.status = 'cancelled'
    return
  }
  if (run.call.name !== RUN_COMMAND || !run.command) {
    run.status = 'error'
    run.error = run.call.name !== RUN_COMMAND ? `unknown tool ${run.call.name}` : 'the command argument is missing'
    return
  }
  if (hasHiddenChars(run.command.replace(/\r?\n/g, '\n'))) {
    run.status = 'error'
    run.error = HIDDEN_CHARS_ERROR
    return
  }
  if (runner.kind === 'terminal') {
    // typed as keystrokes: control characters would act as keys (Enter, Ctrl-C)
    const safe = terminalSafe(run.command)
    if (safe !== run.command.trim() || safe.includes('\n')) {
      run.status = 'error'
      run.error = 'send exactly one command line without control characters; join steps with && or ;'
      return
    }
    // interactive bash/zsh would rewrite it before running: what runs could differ from what was checked
    if (usesHistoryExpansion(safe)) {
      run.status = 'error'
      run.error =
        'not typed: in the terminal, ! and a leading ^ trigger shell history expansion. ' +
        "Rewrite without them: find -not, grep -v, test -e x || ..., awk 'seen[$0]++==0'."
      return
    }
  }
  const onState = (s: 'waiting' | 'running' | 'input') => {
    if (run.status === 'queued' || run.status === 'waiting' || run.status === 'running' || run.status === 'input') {
      run.status = s
      scrollDown()
    }
  }
  if (runner.prepare) {
    // the terminal must be at its prompt before anything is decided or typed
    const prepId = crypto.randomUUID()
    runningExec = prepId
    try {
      await runner.prepare(prepId, onState)
    } catch (e) {
      run.status = 'error'
      run.error = errorMessage(e)
      return
    } finally {
      runningExec = null
    }
    if (aborted) {
      run.status = 'cancelled'
      return
    }
  }
  // read-only commands run on their own only where the runner allows it (bash/zsh with the hook)
  if (run.auto && runner.autoAllowed && !runner.autoAllowed()) run.auto = false
  run.warning = runner.warning?.() ?? undefined
  if (!run.auto && !(await approve(run))) return
  run.status = 'running'
  const execId = crypto.randomUUID()
  runningExec = execId
  try {
    run.output = await runner.run(run.command, execId, { auto: run.auto, onState })
    run.status = run.output.cancelled && !run.output.left ? 'cancelled' : 'done'
  } catch (e) {
    run.status = 'error'
    run.error = errorMessage(e)
  } finally {
    runningExec = null
  }
}

function decide(callId: string, ok: boolean) {
  approvals.get(callId)?.(ok)
}

function stop() {
  aborted = true
  current?.cancel()
  for (const resolve of approvals.values()) resolve(false)
  if (runningExec) props.runner?.cancel(runningExec)
  props.agent?.cancel()
}

function clear() {
  stop()
  messages.splice(0)
}

function onKey(e: KeyboardEvent) {
  // Enter sends, Shift+Enter adds a line; IME composition is left alone.
  if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
    e.preventDefault()
    void send()
  }
}

onMounted(() => {
  if (props.autoPrompt && ai.ready) void send(props.autoPrompt)
})
onBeforeUnmount(stop)

defineExpose({ send, clear })
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col gap-3">
    <EmptyState v-if="!ai.ready" :icon="Sparkles" :title="t('ai.notReady')" :hint="t('ai.notReadyHint')">
      <Button as-child variant="secondary" size="sm" class="mt-2">
        <RouterLink to="/settings">
          <Settings2 />
          {{ t('ai.openSettings') }}
        </RouterLink>
      </Button>
    </EmptyState>

    <template v-else>
      <div ref="scroller" class="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto overscroll-contain pr-1" aria-live="polite">
        <div v-if="!messages.length" class="flex flex-col gap-3 py-2">
          <p class="text-sm text-on-surface-variant">{{ intro ?? t('ai.intro', { name: ai.active?.label ?? '' }) }}</p>
          <div v-if="suggestions?.length" class="flex flex-wrap gap-2">
            <button
              v-for="s in suggestions"
              :key="s"
              type="button"
              class="state-layer rounded-full border border-outline-variant px-3 py-1.5 text-left text-sm"
              @click="send(s)"
            >
              {{ s }}
            </button>
          </div>
        </div>
        <template v-for="(m, i) in messages" :key="i">
        <div v-if="m.role !== 'tool'" :class="m.role === 'user' ? 'self-end' : 'self-stretch'" class="max-w-full">
          <div v-if="m.role === 'user'" class="flex flex-col items-end gap-1">
            <p class="rounded-lg bg-surface-container-highest px-3 py-2 text-sm whitespace-pre-wrap">{{ m.display }}</p>
            <span v-if="m.attached.length" class="flex items-center gap-1 text-xs text-on-surface-variant">
              <Paperclip class="size-3" />
              {{ m.attached.join(', ') }}
            </span>
          </div>
          <template v-else>
            <AiMessage
              :content="m.content"
              :streaming="busy && i === messages.length - 1"
              :can-insert="canInsert"
              @insert="(cmd) => emit('insert', cmd)"
            />
            <div v-if="m.tools?.length" class="mt-2 flex flex-col gap-2">
              <template v-for="r in m.tools" :key="r.call.id">
                <AiAgentCard v-if="r.title" :run="r" @decide="(ok: boolean) => decide(r.call.id, ok)" />
                <AiToolCard v-else :run="r" @decide="(ok: boolean) => decide(r.call.id, ok)" />
              </template>
            </div>
            <p v-if="m.notice && !m.error" class="mt-1 px-1 text-xs text-on-surface-variant">{{ m.notice }}</p>
            <p v-if="m.error" role="alert" class="mt-2 flex gap-2 rounded-md bg-surface-container px-3 py-2 text-sm">
              <span class="mt-1.5 size-2 shrink-0 rounded-full bg-accent-red" aria-hidden="true" />
              <span class="font-mono text-xs break-words">{{ m.error }}</span>
            </p>
          </template>
        </div>
        </template>
      </div>

      <div v-if="available.length" class="flex flex-wrap items-center gap-2" :aria-label="t('ai.attach')">
        <Paperclip class="size-4 text-on-surface-variant" aria-hidden="true" />
        <Chip v-for="c in available" :key="c.id" :selected="on[c.id]" @toggle="on[c.id] = !on[c.id]">{{ c.label }}</Chip>
      </div>

      <form class="flex items-end gap-2" @submit.prevent="send()">
        <Textarea
          v-model="input"
          rows="2"
          class="min-h-11 flex-1 resize-none text-sm"
          :placeholder="t('ai.placeholder')"
          :aria-label="t('ai.placeholder')"
          @keydown="onKey"
        />
        <div class="flex flex-col gap-1">
          <Button
            v-if="messages.length && !busy"
            type="button"
            size="icon-sm"
            variant="ghost"
            :title="t('ai.newChat')"
            :aria-label="t('ai.newChat')"
            @click="clear"
          >
            <Eraser />
          </Button>
          <Button v-if="busy" type="button" size="icon-sm" :title="t('ai.stop')" :aria-label="t('ai.stop')" @click="stop">
            <Square />
          </Button>
          <Button v-else type="submit" size="icon-sm" :disabled="!input.trim()" :title="t('ai.send')" :aria-label="t('ai.send')">
            <SendHorizontal />
          </Button>
        </div>
      </form>
      <p class="-mt-1 px-1 text-[11px] text-on-surface-variant">{{ t('ai.disclaimer', { host: ai.active ? ai.active.label : '' }) }}</p>
    </template>
  </div>
</template>
