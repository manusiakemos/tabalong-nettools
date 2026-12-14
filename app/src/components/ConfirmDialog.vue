<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { useUiStore } from '@/stores/ui'

const { t } = useI18n()
const ui = useUiStore()
const open = computed({
  get: () => !!ui.confirmReq,
  set: (v) => {
    if (!v) ui.settleConfirm(false)
  },
})
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="max-w-sm" :show-close="false">
      <DialogHeader class="pr-0">
        <DialogTitle>{{ ui.confirmReq?.title ?? t('confirm.title') }}</DialogTitle>
        <DialogDescription>{{ ui.confirmReq?.description }}</DialogDescription>
      </DialogHeader>
      <pre
        v-if="ui.confirmReq?.code"
        class="max-h-48 overflow-auto rounded-md bg-terminal px-3 py-2 font-mono text-xs whitespace-pre-wrap break-all text-terminal-fg"
      >{{ ui.confirmReq.code }}</pre>
      <DialogFooter>
        <Button variant="outline" @click="ui.settleConfirm(false)">{{ ui.confirmReq?.cancelLabel ?? t('common.cancel') }}</Button>
        <Button :variant="ui.confirmReq?.destructive ? 'destructive' : 'default'" @click="ui.settleConfirm(true)">
          {{ ui.confirmReq?.confirmLabel ?? t('common.ok') }}
        </Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
