<script setup lang="ts">
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ChevronDown, CircleCheck, CircleX, KeyRound, LoaderCircle, Play, ShieldCheck, TriangleAlert, X } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { isRisky, type AiToolRun } from '@/lib/ai'
import { fmtDuration, stripAnsi } from '@/lib/format'

/** A command the model asked to run: approval buttons, status, and its output. */
const props = defineProps<{ run: AiToolRun }>()
const emit = defineEmits<{ decide: [ok: boolean] }>()

const { t } = useI18n()
const open = ref(false)

const risky = computed(() => isRisky(props.run.command))
const output = computed(() => {
  const o = props.run.output
  if (!o) return ''
  return [stripAnsi(o.stdout), stripAnsi(o.stderr)].filter((x) => x.trim()).join('\n').trimEnd()
})
const failed = computed(() => {
  const o = props.run.output
  return props.run.status === 'error' || (!!o && (o.timedOut || (o.exitCode !== null && o.exitCode !== 0) || !!o.signal))
})
const statusText = computed(() => {
  const r = props.run
  const o = r.output
  switch (r.status) {
    case 'queued':
      return r.auto ? t('ai.tool.autoQueued') : t('ai.tool.queued')
    case 'waiting':
      return t('ai.tool.waiting')
    case 'input':
      return t('ai.tool.input')
    case 'pending':
      return t('ai.tool.pending')
    case 'running':
      return t('ai.tool.running')
    case 'denied':
      return t('ai.tool.denied')
    case 'cancelled':
      return t('ai.tool.cancelled')
    case 'error':
      return r.error ?? t('ai.tool.error')
    default:
      if (!o) return ''
      if (o.left) return t('ai.tool.leftRunning')
      if (o.timedOut) return o.note ? t('ai.tool.timedOutTerminal') : t('ai.tool.timedOut')
      return `${o.exitCode !== null ? t('ai.tool.exit', { code: o.exitCode }) : (o.signal ?? t('ai.tool.finished'))} · ${fmtDuration(o.durationMs)}`
  }
})
</script>

<template>
  <div class="overflow-hidden rounded-[12px] border border-[rgba(var(--grey-50-rgb),.12)] bg-terminal text-terminal-fg">
    <div class="flex items-start gap-2 px-3 pt-2">
      <span class="mt-0.5 shrink-0 font-mono text-xs opacity-60">$</span>
      <code class="min-w-0 flex-1 font-mono text-xs leading-relaxed break-all whitespace-pre-wrap text-terminal-hl">{{ run.command || run.call.name }}</code>
    </div>
    <p v-if="run.reason" class="px-3 pt-1 text-xs opacity-70">{{ run.reason }}</p>
    <p v-if="run.warning && run.status === 'pending'" class="flex items-start gap-1 px-3 pt-1 text-xs text-accent-yellow">
      <TriangleAlert class="mt-0.5 size-3.5 shrink-0" />
      {{ run.warning }}
    </p>

    <div class="flex flex-wrap items-center gap-2 px-3 py-2 text-xs">
      <span v-if="run.auto" class="inline-flex items-center gap-1 opacity-70" :title="t('ai.tool.autoHint')">
        <ShieldCheck class="size-3.5" />
        {{ t('ai.tool.readOnly') }}
      </span>
      <span v-else-if="risky" class="inline-flex items-center gap-1 text-accent-yellow">
        <TriangleAlert class="size-3.5" />
        {{ t('ai.risky') }}
      </span>
      <span class="inline-flex min-w-0 items-center gap-1" :class="failed ? 'text-accent-red' : 'opacity-80'">
        <LoaderCircle v-if="run.status === 'running' || run.status === 'waiting'" class="size-3.5 animate-spin" />
        <KeyRound v-else-if="run.status === 'input'" class="size-3.5 text-accent-yellow" />
        <CircleCheck v-else-if="run.status === 'done' && !failed" class="size-3.5 text-accent-green" />
        <CircleX v-else-if="failed" class="size-3.5" />
        <span class="truncate">{{ statusText }}</span>
      </span>
      <div v-if="run.status === 'pending'" class="ml-auto flex gap-2">
        <Button size="sm" variant="outline" class="border-[rgba(var(--grey-50-rgb),.2)] bg-transparent text-terminal-fg" @click="emit('decide', false)">
          <X />
          {{ t('ai.tool.deny') }}
        </Button>
        <Button size="sm" :variant="risky ? 'destructive' : 'default'" @click="emit('decide', true)">
          <Play />
          {{ t('ai.tool.run') }}
        </Button>
      </div>
      <button
        v-else-if="output"
        type="button"
        class="ml-auto inline-flex min-h-8 items-center gap-1 rounded-full px-2 opacity-80 hover:opacity-100"
        :aria-expanded="open"
        @click="open = !open"
      >
        {{ open ? t('ai.tool.hideOutput') : t('ai.tool.showOutput') }}
        <ChevronDown class="size-3.5 transition-transform" :class="open ? 'rotate-180' : ''" />
      </button>
    </div>
    <pre
      v-if="open && output"
      class="max-h-64 overflow-auto border-t border-[rgba(var(--grey-50-rgb),.06)] px-3 py-2 font-mono text-xs leading-relaxed whitespace-pre-wrap break-all"
    >{{ output }}</pre>
  </div>
</template>
