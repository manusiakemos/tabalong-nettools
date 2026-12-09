<script setup lang="ts">
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { BookmarkPlus, Copy, Download, Share2 } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import ExportDialog from './ExportDialog.vue'
import ServerFormDialog from './ServerFormDialog.vue'
import { copyText, saveFile, shareText, type ExportFormat } from '@/lib/files'
import { reportToCsv, reportToPdf, reportToText, type Report } from '@/lib/report'
import { errorMessage, fileStamp } from '@/lib/format'
import { useUiStore } from '@/stores/ui'
import { emptyServer } from '@/stores/servers'

const props = defineProps<{
  report: () => Report
  fileBase: string
  disabled?: boolean
  saveHost?: string | null
  savePort?: number | null
  showShare?: boolean
}>()

const { t } = useI18n()
const ui = useUiStore()
const exportOpen = ref(false)
const serverOpen = ref(false)
const serverDraft = ref(emptyServer())

async function copy() {
  try {
    await copyText(reportToText(props.report()))
    ui.toast(t('common.copied'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

async function share() {
  try {
    const r = props.report()
    const how = await shareText(r.title, reportToText(r))
    if (how === 'copied') ui.toast(t('common.copied'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

async function doExport(format: ExportFormat) {
  try {
    const r = props.report()
    const base = `${props.fileBase}-${fileStamp()}`
    const content = format === 'pdf' ? await reportToPdf(r) : format === 'csv' ? reportToCsv(r) : reportToText(r)
    const path = await saveFile(base, format, content)
    if (path) ui.toast(t('common.exported', { path }), 'success')
  } catch (e) {
    ui.toast(`${t('export.failed')}: ${errorMessage(e)}`, 'error')
  }
}

function openSave() {
  serverDraft.value = { ...emptyServer(), name: props.saveHost ?? '', host: props.saveHost ?? '', port: props.savePort ?? null }
  serverOpen.value = true
}
</script>

<template>
  <div class="flex flex-wrap items-center gap-2">
    <Button variant="secondary" size="sm" :disabled="disabled" @click="copy">
      <Copy />
      {{ t('common.copy') }}
    </Button>
    <Button variant="secondary" size="sm" :disabled="disabled" @click="exportOpen = true">
      <Download />
      {{ t('common.export') }}
    </Button>
    <Button v-if="showShare" variant="secondary" size="sm" :disabled="disabled" @click="share">
      <Share2 />
      {{ t('common.share') }}
    </Button>
    <Button v-if="saveHost" variant="ghost" size="sm" @click="openSave">
      <BookmarkPlus />
      {{ t('common.saveToServers') }}
    </Button>
    <ExportDialog v-model:open="exportOpen" @pick="doExport" />
    <ServerFormDialog v-model:open="serverOpen" :server="serverDraft" />
  </div>
</template>
