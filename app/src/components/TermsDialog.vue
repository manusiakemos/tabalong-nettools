<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { ShieldCheck } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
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
        <DialogTitle class="flex items-center gap-2">
          <ShieldCheck class="size-5 text-primary" />
          {{ firstRun ? t('terms.title') : t('settings.terms') }}
        </DialogTitle>
        <DialogDescription class="sr-only">{{ t('terms.body1') }}</DialogDescription>
      </DialogHeader>
      <div class="flex flex-col gap-3 text-sm leading-relaxed">
        <p>{{ t('terms.body1') }}</p>
        <p class="rounded-md border-l-2 border-warning bg-warning/10 px-3 py-2 font-medium">{{ t('terms.body2') }}</p>
        <p class="text-muted-foreground">{{ t('terms.body3') }}</p>
      </div>
      <DialogFooter>
        <Button v-if="firstRun" class="w-full sm:w-auto" @click="accept">{{ t('terms.accept') }}</Button>
        <Button v-else variant="outline" @click="ui.termsOpen = false">{{ t('common.close') }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
