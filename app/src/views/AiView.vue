<script setup lang="ts">
import { computed, onMounted, reactive } from 'vue'
import { useI18n } from 'vue-i18n'
import AiChat from '@/components/ai/AiChat.vue'
import HostKeyDialog from '@/components/ssh/HostKeyDialog.vue'
import type { AiMsg } from '@/lib/ai'
import { createDevopsAgent } from '@/lib/devops'
import { useAiStore } from '@/stores/ai'
import { useServersStore } from '@/stores/servers'
import { useSshStore } from '@/stores/ssh'

/**
 * Network Q&A plus the DevOps assistant: the model manages My Server List
 * and runs commands on saved servers over SSH. History stays in memory.
 */
const { t } = useI18n()
const ai = useAiStore()
const servers = useServersStore()
const ssh = useSshStore()
const history = reactive<AiMsg[]>([])
const agent = createDevopsAgent()
const suggestions = computed(() => [t('ai.devopsSuggest1'), t('ai.devopsSuggest2'), t('ai.devopsSuggest3')])

onMounted(() => {
  void servers.load()
  void ssh.loadCredentials()
})
</script>

<template>
  <div class="mx-auto flex h-full w-full max-w-3xl flex-col gap-3 p-4 medium:p-6">
    <section class="flex min-h-0 flex-1 flex-col gap-3 rounded-lg bg-surface-container p-4 medium:p-6">
      <p v-if="ai.ready && ai.active" class="font-mono text-xs text-on-surface-variant">{{ ai.active.label }} · {{ ai.active.model }}</p>
      <AiChat mode="devops" :history="history" :suggestions="suggestions" :agent="agent" :intro="t('ai.devopsIntro', { name: ai.active?.label ?? '' })" />
    </section>
    <HostKeyDialog :prompt="agent.hostKey.value" @reply="agent.replyHostKey" />
  </div>
</template>
