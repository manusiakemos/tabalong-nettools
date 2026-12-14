<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Eraser, Paperclip, SendHorizontal, Settings2, Sparkles, Square } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Textarea } from '@/components/ui/textarea'
import { Chip } from '@/components/ui/chip'
import EmptyState from '@/components/EmptyState.vue'
import AiMessage from './AiMessage.vue'
import { head, isCutShort, systemPrompt, tail, withContext, type AiContextSource, type AiMode, type AiMsg } from '@/lib/ai'
import { errorMessage } from '@/lib/format'
import type { AiChatMessage } from '@/lib/ipc'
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
  canInsert?: boolean
  /** parent-owned history (mutated in place) to keep the chat across open/close */
  history?: AiMsg[]
}>()
const emit = defineEmits<{ insert: [command: string] }>()

const { t } = useI18n()
const ai = useAiStore()

const MAX_HISTORY = 40

const messages: AiMsg[] = props.history ?? reactive<AiMsg[]>([])
const input = ref('')
const busy = ref(false)
const on = reactive<Record<string, boolean>>({})
const scroller = ref<HTMLElement | null>(null)
let current: AiStream | null = null
/** Stop was pressed (or the chat closed) before the request id was known */
let aborted = false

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
  const answer = reactive<AiMsg>({ role: 'assistant', content: '', display: '', attached: [] })
  messages.push(answer)
  busy.value = true
  scrollDown()

  const history: AiChatMessage[] = messages
    .slice(0, -1)
    .filter((m) => !m.error && (m.role === 'user' || m.content))
    .slice(-MAX_HISTORY)
    .map((m) => ({ role: m.role, content: m.content }))
  try {
    current = await ai.ask(
      systemPrompt(props.mode, { host: props.host }),
      history,
      (delta) => {
        answer.content += delta
        scrollDown()
      },
      () => aborted,
    )
    if (!current) {
      // consent declined or stopped before sending: drop the question
      messages.splice(-2, 2)
      for (const id of consumed) on[id] = true
      if (!aborted) input.value = question
      return
    }
    const reason = await current.done
    if (reason === 'cancelled') answer.notice = t('ai.stopped')
    else if (isCutShort(reason)) answer.notice = t('ai.cutShort', { reason })
    else if (!answer.content.trim()) answer.notice = t('ai.emptyAnswer')
  } catch (e) {
    answer.error = errorMessage(e)
  } finally {
    current = null
    busy.value = false
    scrollDown()
  }
}

function stop() {
  aborted = true
  current?.cancel()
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
          <p class="text-sm text-on-surface-variant">{{ t('ai.intro', { name: ai.active?.label ?? '' }) }}</p>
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
        <div v-for="(m, i) in messages" :key="i" :class="m.role === 'user' ? 'self-end' : 'self-stretch'" class="max-w-full">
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
            <p v-if="m.notice && !m.error" class="mt-1 px-1 text-xs text-on-surface-variant">{{ m.notice }}</p>
            <p v-if="m.error" role="alert" class="mt-2 flex gap-2 rounded-md bg-surface-container px-3 py-2 text-sm">
              <span class="mt-1.5 size-2 shrink-0 rounded-full bg-accent-red" aria-hidden="true" />
              <span class="font-mono text-xs break-words">{{ m.error }}</span>
            </p>
          </template>
        </div>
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
