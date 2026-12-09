<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import { FileText, Sheet as SheetIcon, FileDown, Braces } from 'lucide-vue-next'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Sheet, SheetContent } from '@/components/ui/sheet'
import ListItem from './ListItem.vue'
import type { ExportFormat } from '@/lib/files'
import { useWindowClass } from '@/composables/useWindowClass'

const open = defineModel<boolean>('open', { default: false })
const props = withDefaults(defineProps<{ formats?: ExportFormat[] }>(), { formats: () => ['txt', 'csv', 'pdf'] })
const emit = defineEmits<{ pick: [format: ExportFormat] }>()
const { t } = useI18n()
const { compact } = useWindowClass()

const icons = { txt: FileText, csv: SheetIcon, pdf: FileDown, json: Braces }

function pick(f: ExportFormat) {
  open.value = false
  emit('pick', f)
}
</script>

<template>
  <!-- Compact: MD3 modal bottom sheet. Medium+: dialog. -->
  <Sheet v-if="compact" v-model:open="open">
    <SheetContent side="bottom">
      <div class="px-2">
        <DialogTitle class="text-lg">{{ t('export.title') }}</DialogTitle>
        <DialogDescription class="mt-1">{{ t('export.desc') }}</DialogDescription>
      </div>
      <ul class="-mx-2">
        <li v-for="f in props.formats" :key="f">
          <ListItem as="button" :icon="icons[f]" :headline="t(`export.${f}`)" @click="pick(f)" />
        </li>
      </ul>
    </SheetContent>
  </Sheet>
  <Dialog v-else v-model:open="open">
    <DialogContent class="max-w-sm">
      <DialogHeader>
        <DialogTitle>{{ t('export.title') }}</DialogTitle>
        <DialogDescription>{{ t('export.desc') }}</DialogDescription>
      </DialogHeader>
      <ul class="-mx-3 -mb-2">
        <li v-for="f in props.formats" :key="f">
          <ListItem as="button" :icon="icons[f]" :headline="t(`export.${f}`)" dense @click="pick(f)" />
        </li>
      </ul>
    </DialogContent>
  </Dialog>
</template>
