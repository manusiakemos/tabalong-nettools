<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { Download, LoaderCircle } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Progress } from '@/components/ui/progress'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { fmtBytes } from '@/lib/format'
import { useUpdaterStore } from '@/stores/updater'

const { t } = useI18n()
const up = useUpdaterStore()

const open = computed({
  get: () => up.dialogOpen,
  set: (v) => {
    if (!v) up.dismiss()
  },
})

const title = computed(() => {
  switch (up.status) {
    case 'available':
      return t('update.available', { v: up.update?.version ?? '' })
    case 'downloading':
    case 'installing':
      return t('update.installingTitle', { v: up.update?.version ?? '' })
    case 'none':
      return t('update.none')
    case 'error':
      return t('update.failed')
    default:
      return t('update.checking')
  }
})

onMounted(() => up.checkOnStartup())
</script>

<template>
  <Dialog v-if="up.supported" v-model:open="open">
    <DialogContent class="max-w-md" :show-close="!up.busy">
      <DialogHeader>
        <DialogTitle>{{ title }}</DialogTitle>
        <DialogDescription v-if="up.status === 'available'">
          {{ t('update.currentVersion', { v: up.update?.currentVersion ?? '' }) }}
        </DialogDescription>
        <DialogDescription v-else-if="up.status === 'none'">{{ t('update.noneBody') }}</DialogDescription>
        <DialogDescription v-else-if="up.status === 'error'" class="break-words">{{ up.error }}</DialogDescription>
        <DialogDescription v-else-if="up.status === 'installing'">{{ t('update.restarting') }}</DialogDescription>
      </DialogHeader>

      <div
        v-if="up.status === 'available' && up.update?.body"
        class="max-h-56 overflow-auto rounded-lg bg-surface-container-high px-4 py-3 text-sm whitespace-pre-wrap"
      >
        <p class="mb-1 text-xs font-medium text-on-surface-variant">{{ t('update.notes') }}</p>
        {{ up.update.body }}
      </div>

      <div v-if="up.status === 'downloading'" class="flex flex-col gap-1.5" aria-live="polite">
        <Progress :model-value="up.pct ?? 0" />
        <p class="font-mono text-xs text-on-surface-variant tabular">
          {{ fmtBytes(up.downloaded) }}<template v-if="up.total"> / {{ fmtBytes(up.total) }}</template>
        </p>
      </div>

      <DialogFooter>
        <template v-if="up.status === 'available'">
          <Button variant="outline" @click="up.dismiss()">{{ t('update.later') }}</Button>
          <Button @click="up.install()">
            <Download />
            {{ t('update.install') }}
          </Button>
        </template>
        <template v-else-if="up.status === 'error' && up.update">
          <Button variant="outline" @click="up.dismiss()">{{ t('common.close') }}</Button>
          <Button @click="up.install()">
            <Download />
            {{ t('update.retry') }}
          </Button>
        </template>
        <Button v-else-if="up.busy" disabled>
          <LoaderCircle class="animate-spin" />
          {{ up.status === 'checking' ? t('update.checking') : t('update.downloading') }}
        </Button>
        <Button v-else variant="outline" @click="up.dismiss()">{{ t('common.close') }}</Button>
      </DialogFooter>
    </DialogContent>
  </Dialog>
</template>
