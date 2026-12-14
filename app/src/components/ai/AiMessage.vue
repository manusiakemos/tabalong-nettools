<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { Copy, TerminalSquare, TriangleAlert } from 'lucide-vue-next'
import { cleanCommand, isRisky, isShell, segments } from '@/lib/ai'
import { copyText } from '@/lib/files'
import { useUiStore } from '@/stores/ui'

/** One assistant answer: Markdown text plus code blocks with Copy and (SSH) Insert. */
const props = defineProps<{ content: string; streaming?: boolean; canInsert?: boolean }>()
const emit = defineEmits<{ insert: [command: string] }>()

const { t } = useI18n()
const ui = useUiStore()

const parts = computed(() => segments(props.content))

async function copy(code: string, lang: string) {
  await copyText(isShell(lang) ? cleanCommand(code) : code)
  ui.toast(t('common.copied'), 'success')
}

const btn =
  'state-layer inline-flex min-h-9 items-center gap-1.5 rounded-full px-2.5 text-xs text-terminal-fg hover:text-terminal-hl disabled:opacity-40'
</script>

<template>
  <div class="flex flex-col gap-2">
    <template v-for="(p, i) in parts" :key="i">
      <!-- eslint-disable-next-line vue/no-v-html -- markdown-it with html disabled -->
      <div v-if="p.type === 'text'" class="ai-md" v-html="p.html" />
      <div v-else class="overflow-hidden rounded-[12px] border border-[rgba(var(--grey-50-rgb),.12)] bg-terminal">
        <div class="flex items-center gap-1 border-b border-[rgba(var(--grey-50-rgb),.06)] py-0.5 pr-1 pl-3 text-terminal-fg">
          <span class="font-mono text-xs opacity-70">{{ p.lang || 'text' }}</span>
          <span v-if="isShell(p.lang) && isRisky(p.code)" class="ml-1 inline-flex items-center gap-1 text-xs text-accent-yellow">
            <TriangleAlert class="size-3.5" />
            {{ t('ai.risky') }}
          </span>
          <div class="ml-auto flex items-center">
            <button type="button" :class="btn" :disabled="p.open" :aria-label="t('common.copy')" @click="copy(p.code, p.lang)">
              <Copy class="size-3.5" />
              {{ t('common.copy') }}
            </button>
            <button
              v-if="canInsert && isShell(p.lang)"
              type="button"
              :class="btn"
              :disabled="p.open || streaming"
              :title="t('ai.insertHint')"
              @click="emit('insert', cleanCommand(p.code))"
            >
              <TerminalSquare class="size-3.5" />
              {{ t('ai.insert') }}
            </button>
          </div>
        </div>
        <pre class="overflow-x-auto px-3 py-2 font-mono text-xs leading-relaxed text-terminal-fg"><code>{{ p.code }}</code></pre>
      </div>
    </template>
    <span v-if="streaming && !content" class="inline-flex gap-1 py-2" :aria-label="t('ai.thinking')">
      <span class="size-1.5 animate-pulse rounded-full bg-on-surface-variant" />
      <span class="size-1.5 animate-pulse rounded-full bg-on-surface-variant [animation-delay:150ms]" />
      <span class="size-1.5 animate-pulse rounded-full bg-on-surface-variant [animation-delay:300ms]" />
    </span>
  </div>
</template>
