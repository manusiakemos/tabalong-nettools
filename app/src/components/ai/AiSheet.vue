<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { Sparkles, X } from 'lucide-vue-next'
import { Sheet, SheetClose, SheetContent, DialogTitle as SheetTitle, DialogDescription as SheetDescription } from '@/components/ui/sheet'
import AiChat from './AiChat.vue'
import type { AiCommandRunner, AiContextSource, AiMode, AiMsg } from '@/lib/ai'
import { useWindowClass } from '@/composables/useWindowClass'

/** AI chat in a side sheet (medium+) or bottom sheet (compact). Without `history` the chat starts fresh each time it opens. */
const open = defineModel<boolean>('open', { default: false })
defineProps<{
  title: string
  description?: string
  mode: AiMode
  host?: string
  contexts?: AiContextSource[]
  autoPrompt?: string
  suggestions?: string[]
  canInsert?: boolean
  history?: AiMsg[]
  runner?: AiCommandRunner
  session?: { busy: boolean }
}>()
const emit = defineEmits<{ insert: [command: string] }>()

const { t } = useI18n()
const { compact } = useWindowClass()
</script>

<template>
  <Sheet v-model:open="open">
    <SheetContent :side="compact ? 'bottom' : 'right'" :class="compact ? 'h-[85dvh]' : 'max-w-md'">
      <div class="flex items-start gap-3">
        <Sparkles class="mt-0.5 size-5 shrink-0" :stroke-width="1.7" />
        <div class="flex min-w-0 flex-1 flex-col gap-0.5">
          <SheetTitle class="text-base">{{ title }}</SheetTitle>
          <SheetDescription v-if="description" class="truncate text-xs">{{ description }}</SheetDescription>
        </div>
        <slot name="actions" />
        <SheetClose
          class="state-layer tap -mt-2 -mr-2 inline-flex shrink-0 items-center justify-center rounded-full text-on-surface-variant medium:min-h-9 medium:min-w-9"
          :aria-label="t('common.close')"
        >
          <X class="size-5" />
        </SheetClose>
      </div>
      <AiChat
        v-if="open"
        :mode="mode"
        :host="host"
        :contexts="contexts"
        :auto-prompt="autoPrompt"
        :suggestions="suggestions"
        :can-insert="canInsert"
        :history="history"
        :runner="runner"
        :session="session"
        @insert="(cmd) => emit('insert', cmd)"
      />
    </SheetContent>
  </Sheet>
</template>
