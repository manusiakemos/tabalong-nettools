<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { FileText, Sheet as SheetIcon, FileDown } from 'lucide-vue-next'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import type { ExportFormat } from '@/lib/files'

const open = defineModel<boolean>('open', { default: false })
const props = withDefaults(defineProps<{ formats?: ExportFormat[] }>(), { formats: () => ['txt', 'csv', 'pdf'] })
const emit = defineEmits<{ pick: [format: ExportFormat] }>()
const { t } = useI18n()

const icons = { txt: FileText, csv: SheetIcon, pdf: FileDown, json: FileText }

function pick(f: ExportFormat) {
  open.value = false
  emit('pick', f)
}
</script>

<template>
  <Dialog v-model:open="open">
    <DialogContent class="max-w-sm">
      <DialogHeader>
        <DialogTitle>{{ t('export.title') }}</DialogTitle>
        <DialogDescription>{{ t('export.desc') }}</DialogDescription>
      </DialogHeader>
      <div class="flex flex-col gap-1">
        <button
          v-for="f in props.formats"
          :key="f"
          type="button"
          class="tap flex items-center gap-3 rounded-md px-3 text-left text-sm hover:bg-muted"
          @click="pick(f)"
        >
          <component :is="icons[f]" class="size-4 text-muted-foreground" />
          {{ t(`export.${f}`) }}
        </button>
      </div>
    </DialogContent>
  </Dialog>
</template>
