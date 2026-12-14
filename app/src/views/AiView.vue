<script setup lang="ts">
import { computed, reactive } from 'vue'
import { useI18n } from 'vue-i18n'
import AiChat from '@/components/ai/AiChat.vue'
import type { AiMsg } from '@/lib/ai'
import { useAiStore } from '@/stores/ai'

/** General network Q&A with the active provider. History stays in memory while the app runs. */
const { t } = useI18n()
const ai = useAiStore()
const history = reactive<AiMsg[]>([])
const suggestions = computed(() => [t('ai.generalSuggest1'), t('ai.generalSuggest2'), t('ai.generalSuggest3')])
</script>

<template>
  <div class="mx-auto flex h-full w-full max-w-3xl flex-col gap-3 p-4 medium:p-6">
    <section class="flex min-h-0 flex-1 flex-col gap-3 rounded-lg bg-surface-container p-4 medium:p-6">
      <p v-if="ai.ready && ai.active" class="font-mono text-xs text-on-surface-variant">{{ ai.active.label }} · {{ ai.active.model }}</p>
      <AiChat mode="general" :history="history" :suggestions="suggestions" />
    </section>
  </div>
</template>
