<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { ShieldCheck } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import AppMark from './AppMark.vue'
import { useSettingsStore } from '@/stores/settings'
import { useUiStore } from '@/stores/ui'
import { errorMessage } from '@/lib/format'

const { t } = useI18n()
const settings = useSettingsStore()
const ui = useUiStore()

const firstRun = computed(() => settings.loaded && !settings.values.acceptedTerms)
const open = computed({
  get: () => firstRun.value || ui.termsOpen,
  set: (v) => {
    if (!v && !firstRun.value) ui.termsOpen = false
  },
})

async function accept() {
  try {
    await settings.set('acceptedTerms', true)
  } catch (e) {
    // Keep the user moving; persist again next launch.
    settings.values.acceptedTerms = true
    ui.toast(errorMessage(e), 'error')
  }
  ui.termsOpen = false
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="max-w-md" :show-close="!firstRun" :dismissable="!firstRun">
      <DialogHeader>
        <AppMark v-if="firstRun" :size="40" class="mb-2" />
        <DialogTitle class="flex items-center gap-2">
          <ShieldCheck v-if="!firstRun" class="size-5" :stroke-width="1.7" />
          {{ firstRun ? t('terms.title') : t('settings.terms') }}
        </DialogTitle>
        <DialogDescription class="sr-only">{{ t('terms.body1') }}</DialogDescription>
      </DialogHeader>
      <div class="flex flex-col gap-3 text-sm leading-relaxed">
        <p>{{ t('terms.body1') }}</p>
        <p class="flex gap-3 rounded-md bg-surface-container px-4 py-3 font-medium">
          <span class="mt-[0.45rem] size-2 shrink-0 rounded-full bg-accent-yellow" aria-hidden="true" />
          <span>{{ t('terms.body2') }}</span>
        </p>
        <p class="text-on-surface-variant">{{ t('terms.body3') }}</p>
      </div>
      <DialogFooter>
        <Button v-if="firstRun" class="w-full medium:w-auto" @click="accept">{{ t('terms.accept') }}</Button>
        <Button v-else variant="outline" @click="ui.termsOpen = false">{{ t('common.close') }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
