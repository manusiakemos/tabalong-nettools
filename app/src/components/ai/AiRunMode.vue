<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { SquareTerminal, Workflow } from 'lucide-vue-next'

/** Where the SSH assistant runs its commands: the user's terminal or a separate channel. */
const mode = defineModel<'terminal' | 'exec'>({ required: true })
defineProps<{ disabled?: boolean }>()
const { t } = useI18n()

const btn = (on: boolean) =>
  on ? 'bg-surface text-on-surface shadow-sm' : 'text-on-surface-variant hover:bg-state-hover hover:text-on-surface'
</script>

<template>
  <div role="radiogroup" :aria-label="t('ai.runMode')" class="inline-flex shrink-0 gap-0.5 rounded-full border border-outline-variant bg-secondary p-0.5">
    <button
      type="button"
      role="radio"
      :aria-checked="mode === 'terminal'"
      :disabled="disabled"
      :title="t('ai.runTerminalHint')"
      class="inline-flex min-h-8 items-center gap-1 rounded-full px-2.5 text-xs transition-colors disabled:opacity-50"
      :class="btn(mode === 'terminal')"
      @click="mode = 'terminal'"
    >
      <SquareTerminal class="size-3.5" />
      {{ t('ai.runTerminal') }}
    </button>
    <button
      type="button"
      role="radio"
      :aria-checked="mode === 'exec'"
      :disabled="disabled"
      :title="t('ai.runExecHint')"
      class="inline-flex min-h-8 items-center gap-1 rounded-full px-2.5 text-xs transition-colors disabled:opacity-50"
      :class="btn(mode === 'exec')"
      @click="mode = 'exec'"
    >
      <Workflow class="size-3.5" />
      {{ t('ai.runExec') }}
    </button>
  </div>
</template>
