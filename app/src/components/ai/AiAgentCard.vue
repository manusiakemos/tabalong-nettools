<script setup lang="ts">
import { computed, reactive } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  ChevronDown,
  CircleCheck,
  CircleMinus,
  CircleX,
  List,
  LoaderCircle,
  Pencil,
  Play,
  Plus,
  ShieldCheck,
  SquareTerminal,
  Trash2,
  TriangleAlert,
  Wrench,
  X,
} from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import type { AiTargetRun, AiToolRun } from '@/lib/ai'
import { ADD_SERVER, LIST_SERVERS, REMOVE_SERVER, RUN_ON_SERVERS, UPDATE_SERVER, execFailed } from '@/lib/devops'
import { fmtDuration, stripAnsi } from '@/lib/format'

/** A DevOps tool call: what it does, approval buttons, and per-server results. */
const props = defineProps<{ run: AiToolRun }>()
const emit = defineEmits<{ decide: [ok: boolean] }>()

const { t } = useI18n()
/** expanded outputs, by server id */
const open = reactive<Record<string, boolean>>({})

const ICONS = {
  [LIST_SERVERS]: List,
  [ADD_SERVER]: Plus,
  [UPDATE_SERVER]: Pencil,
  [REMOVE_SERVER]: Trash2,
  [RUN_ON_SERVERS]: SquareTerminal,
} as Record<string, typeof Wrench>
const icon = computed(() => ICONS[props.run.call.name] ?? Wrench)

const targetFailed = (x: AiTargetRun) => x.status === 'error' || (x.status === 'done' && !!x.output && execFailed(x.output))

const failed = computed(() => props.run.status === 'error' || (props.run.status === 'done' && (props.run.targets ?? []).some(targetFailed)))

const statusText = computed(() => {
  const r = props.run
  switch (r.status) {
    case 'queued':
      return r.auto ? t('ai.tool.autoQueued') : t('ai.tool.queued')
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
    default: {
      const ts = r.targets
      if (!ts?.length) return t('ai.tool.finished')
      const ok = ts.filter((x) => x.status === 'done' && !targetFailed(x)).length
      const bad = ts.filter(targetFailed).length
      const skipped = ts.filter((x) => x.status === 'skipped').length
      return [
        t('ai.devops.ok', { n: ok }),
        bad && t('ai.devops.failed', { n: bad }),
        skipped && t('ai.devops.skipped', { n: skipped }),
      ]
        .filter(Boolean)
        .join(' · ')
    }
  }
})

function targetText(x: AiTargetRun): string {
  const o = x.output
  switch (x.status) {
    case 'queued':
      return t('ai.devops.target.queued')
    case 'running':
      return t('ai.tool.running')
    case 'skipped':
      return t('ai.devops.target.noCredential')
    case 'cancelled':
      return t('ai.tool.cancelled')
    case 'error':
      return x.error ?? t('ai.tool.error')
    default:
      if (!o) return ''
      if (o.timedOut) return t('ai.devops.target.timedOut', { time: fmtDuration(o.durationMs) })
      if (o.exitCode === null && !o.signal) return t('ai.devops.target.noExit')
      return `${o.exitCode !== null ? t('ai.tool.exit', { code: o.exitCode }) : o.signal} · ${fmtDuration(o.durationMs)}`
  }
}

function outputOf(x: AiTargetRun): string {
  const o = x.output
  if (!o) return ''
  return [stripAnsi(o.stdout), stripAnsi(o.stderr)].filter((s) => s.trim()).join('\n').trimEnd()
}
</script>

<template>
  <div class="overflow-hidden rounded-[12px] border border-[rgba(var(--grey-50-rgb),.12)] bg-terminal text-terminal-fg">
    <div class="flex items-center gap-2 px-3 pt-2 text-xs">
      <component :is="icon" class="size-3.5 shrink-0 opacity-70" aria-hidden="true" />
      <span class="min-w-0 flex-1 truncate font-medium">{{ run.title }}</span>
    </div>
    <div v-if="run.command" class="flex items-start gap-2 px-3 pt-1.5">
      <span class="mt-0.5 shrink-0 font-mono text-xs opacity-60">$</span>
      <code class="min-w-0 flex-1 font-mono text-xs leading-relaxed break-all whitespace-pre-wrap text-terminal-hl">{{ run.command }}</code>
    </div>
    <p v-if="run.reason" class="px-3 pt-1 text-xs opacity-70">{{ run.reason }}</p>
    <p v-if="run.warning && (run.status === 'pending' || run.status === 'queued')" class="flex items-start gap-1 px-3 pt-1 text-xs text-accent-yellow">
      <TriangleAlert class="mt-0.5 size-3.5 shrink-0" />
      {{ run.warning }}
    </p>

    <dl v-if="run.fields?.length" class="mx-3 mt-2 grid grid-cols-[auto_1fr] gap-x-3 gap-y-1 text-xs">
      <template v-for="f in run.fields" :key="f.label">
        <dt class="opacity-60">{{ f.label }}</dt>
        <dd class="min-w-0 font-mono break-all">{{ f.value }}</dd>
      </template>
    </dl>

    <ul v-if="run.targets?.length" class="mx-3 mt-2 flex flex-col divide-y divide-[rgba(var(--grey-50-rgb),.08)] rounded-md border border-[rgba(var(--grey-50-rgb),.08)]">
      <li v-for="x in run.targets" :key="x.serverId" class="text-xs">
        <component
          :is="outputOf(x) ? 'button' : 'div'"
          :type="outputOf(x) ? 'button' : undefined"
          class="flex min-h-9 w-full items-center gap-2 px-2.5 py-1.5 text-left"
          :class="outputOf(x) ? 'hover:bg-[rgba(var(--grey-50-rgb),.04)]' : ''"
          :aria-expanded="outputOf(x) ? !!open[x.serverId] : undefined"
          @click="outputOf(x) && (open[x.serverId] = !open[x.serverId])"
        >
          <LoaderCircle v-if="x.status === 'running'" class="size-3.5 shrink-0 animate-spin" />
          <CircleX v-else-if="targetFailed(x)" class="size-3.5 shrink-0 text-accent-red" />
          <CircleCheck v-else-if="x.status === 'done'" class="size-3.5 shrink-0 text-accent-green" />
          <CircleMinus v-else class="size-3.5 shrink-0 opacity-50" />
          <span class="min-w-0 truncate">{{ x.name }}</span>
          <span class="min-w-0 truncate font-mono opacity-50" :title="x.login ?? x.host">{{ x.login ?? x.host }}</span>
          <span class="ml-auto min-w-0 truncate pl-2 text-right" :class="targetFailed(x) ? 'text-accent-red' : 'opacity-70'">{{ targetText(x) }}</span>
          <ChevronDown v-if="outputOf(x)" class="size-3.5 shrink-0 opacity-70 transition-transform" :class="open[x.serverId] ? 'rotate-180' : ''" />
        </component>
        <pre
          v-if="open[x.serverId] && outputOf(x)"
          class="max-h-64 overflow-auto border-t border-[rgba(var(--grey-50-rgb),.06)] px-2.5 py-2 font-mono text-xs leading-relaxed whitespace-pre-wrap break-all"
        >{{ outputOf(x) }}</pre>
      </li>
    </ul>

    <div class="flex flex-wrap items-center gap-2 px-3 py-2 text-xs">
      <span v-if="run.auto" class="inline-flex items-center gap-1 opacity-70" :title="t('ai.tool.autoHint')">
        <ShieldCheck class="size-3.5" />
        {{ run.call.name === RUN_ON_SERVERS ? t('ai.tool.readOnly') : t('ai.devops.localOnly') }}
      </span>
      <span v-else-if="run.danger" class="inline-flex items-center gap-1 text-accent-yellow">
        <TriangleAlert class="size-3.5" />
        {{ t('ai.risky') }}
      </span>
      <span class="inline-flex min-w-0 items-center gap-1" :class="failed ? 'text-accent-red' : 'opacity-80'">
        <LoaderCircle v-if="run.status === 'running'" class="size-3.5 animate-spin" />
        <CircleCheck v-else-if="run.status === 'done' && !failed" class="size-3.5 text-accent-green" />
        <CircleX v-else-if="failed" class="size-3.5" />
        <span class="truncate">{{ statusText }}</span>
      </span>
      <div v-if="run.status === 'pending'" class="ml-auto flex gap-2">
        <Button size="sm" variant="outline" class="border-[rgba(var(--grey-50-rgb),.2)] bg-transparent text-terminal-fg" @click="emit('decide', false)">
          <X />
          {{ t('ai.tool.deny') }}
        </Button>
        <Button size="sm" :variant="run.danger ? 'destructive' : 'default'" @click="emit('decide', true)">
          <Play />
          {{ run.approveLabel ?? t('ai.tool.run') }}
        </Button>
      </div>
    </div>
  </div>
</template>
