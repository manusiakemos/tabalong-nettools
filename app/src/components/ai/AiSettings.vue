<script setup lang="ts">
import { onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { Pencil, Plus, Sparkles, Trash2 } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Switch } from '@/components/ui/switch'
import { Label } from '@/components/ui/label'
import AiProviderDialog from './AiProviderDialog.vue'
import type { AiProvider } from '@/lib/ipc'
import { errorMessage } from '@/lib/format'
import { hostOf, useAiStore } from '@/stores/ai'
import { useSettingsStore } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'

/** Settings > AI: on/off, provider profiles (keys in the OS keychain), active provider. */
const { t } = useI18n()
const ai = useAiStore()
const settings = useSettingsStore()
const ui = useUiStore()

const dialogOpen = ref(false)
const editing = ref<AiProvider | null>(null)

onMounted(() => void ai.refreshKeys())

async function toggle(on: boolean) {
  try {
    await settings.set('aiEnabled', on)
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

function add() {
  editing.value = null
  dialogOpen.value = true
}

function edit(p: AiProvider) {
  editing.value = p
  dialogOpen.value = true
}

async function remove(p: AiProvider) {
  const ok = await ui.confirm({
    title: t('ai.deleteTitle'),
    description: t('ai.deleteBody', { name: p.label }),
    confirmLabel: t('common.delete'),
    destructive: true,
  })
  if (!ok) return
  try {
    await ai.deleteProvider(p.id)
    ui.toast(t('ai.providerDeleted'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

const iconBtn =
  'state-layer tap inline-flex shrink-0 items-center justify-center rounded-full text-on-surface-variant hover:text-on-surface medium:min-h-9 medium:min-w-9'
const row = 'flex flex-col gap-3 border-b border-outline-variant px-5 py-5 last:border-b-0 medium:px-6'
</script>

<template>
  <section>
    <h2 class="section-label mb-2 px-2">{{ t('ai.settingsTitle') }}</h2>
    <div class="overflow-hidden rounded-lg bg-surface-container">
      <div :class="row">
        <div class="flex items-center justify-between gap-4">
          <Label for="set-ai" class="text-sm font-medium">{{ t('ai.enable') }}</Label>
          <Switch id="set-ai" :model-value="settings.values.aiEnabled" @update:model-value="(v: boolean) => toggle(v)" />
        </div>
        <p class="text-xs text-on-surface-variant">{{ t('ai.enableHint') }}</p>
      </div>

      <div v-if="settings.values.aiEnabled" :class="row">
        <div class="flex items-center gap-3">
          <span class="flex-1 text-sm font-medium">{{ t('ai.providers') }}</span>
          <Button size="sm" variant="secondary" @click="add">
            <Plus />
            {{ t('ai.addProvider') }}
          </Button>
        </div>
        <p class="text-xs text-on-surface-variant">{{ ai.keychain === false ? t('ai.keyMemoryHint') : t('ai.providersHint') }}</p>
        <ul v-if="ai.providers.length" class="-mx-2 flex flex-col" role="radiogroup" :aria-label="t('ai.activeProvider')">
          <li v-for="p in ai.providers" :key="p.id" class="flex items-center gap-3 rounded-md px-2 py-1.5">
            <button
              type="button"
              role="radio"
              :aria-checked="ai.active?.id === p.id"
              class="state-layer flex min-w-0 flex-1 items-center gap-3 rounded-md py-1 text-left"
              @click="ai.setActive(p.id)"
            >
              <span
                class="inline-flex size-10 shrink-0 items-center justify-center rounded-full ring-1"
                :class="ai.active?.id === p.id ? 'bg-primary text-on-primary ring-primary' : 'bg-surface ring-outline-variant'"
              >
                <Sparkles class="size-[18px]" :stroke-width="1.7" />
              </span>
              <span class="flex min-w-0 flex-1 flex-col">
                <span class="truncate text-sm font-ui">
                  {{ p.label }}
                  <span v-if="ai.active?.id === p.id" class="text-xs text-on-surface-variant">· {{ t('ai.active') }}</span>
                </span>
                <span class="truncate font-mono text-xs text-on-surface-variant">
                  {{ p.model || t('ai.noModel') }} · {{ hostOf(p.baseUrl) }}{{ ai.hasKey[p.id] ? '' : ` · ${t('ai.noKey')}` }}
                </span>
              </span>
            </button>
            <button type="button" :class="iconBtn" :aria-label="`${t('common.edit')} ${p.label}`" @click="edit(p)">
              <Pencil class="size-4" />
            </button>
            <button type="button" :class="iconBtn" :aria-label="`${t('common.delete')} ${p.label}`" @click="remove(p)">
              <Trash2 class="size-4" />
            </button>
          </li>
        </ul>
        <p v-else class="text-sm text-on-surface-variant">{{ t('ai.noProviders') }}</p>
      </div>
    </div>
    <AiProviderDialog v-model:open="dialogOpen" :provider="editing" />
  </section>
</template>
