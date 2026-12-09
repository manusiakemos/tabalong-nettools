<script setup lang="ts">
import { computed, onActivated, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { ArrowDown, ArrowUp, Download, EllipsisVertical, Plus, Search, Server as ServerIcon, Upload } from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Badge } from '@/components/ui/badge'
import EmptyState from '@/components/EmptyState.vue'
import ExportDialog from '@/components/ExportDialog.vue'
import ServerFormDialog from '@/components/ServerFormDialog.vue'
import ToolPickerSheet from '@/components/ToolPickerSheet.vue'
import type { Server } from '@/lib/ipc'
import { openTextFile, saveFile, type ExportFormat } from '@/lib/files'
import { errorMessage, fileStamp } from '@/lib/format'
import { parseServersFile, serversToCsv, serversToJson } from '@/lib/serverIo'
import { emptyServer, useServersStore } from '@/stores/servers'
import { useUiStore } from '@/stores/ui'

const { t } = useI18n()
const servers = useServersStore()
const ui = useUiStore()

const query = ref('')
const formOpen = ref(false)
const draft = ref<Server>(emptyServer())
const pickerOpen = ref(false)
const picked = ref<Server | null>(null)
const exportOpen = ref(false)

onMounted(() => void servers.load())
onActivated(() => void servers.load())

const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  if (!q) return servers.list
  return servers.list.filter((s) =>
    [s.name, s.host, s.group, s.notes, ...s.tags].some((v) => v.toLowerCase().includes(q)),
  )
})

const grouped = computed(() => {
  const map = new Map<string, Server[]>()
  for (const s of filtered.value) {
    const g = s.group.trim()
    if (!map.has(g)) map.set(g, [])
    map.get(g)!.push(s)
  }
  // Named groups alphabetically, ungrouped last
  return [...map.entries()].sort(([a], [b]) => (a === '' ? 1 : b === '' ? -1 : a.localeCompare(b)))
})

function add() {
  draft.value = emptyServer()
  formOpen.value = true
}

function edit(s: Server) {
  draft.value = { ...s, tags: [...s.tags] }
  formOpen.value = true
}

function open(s: Server) {
  picked.value = s
  pickerOpen.value = true
}

async function remove(s: Server) {
  const ok = await ui.confirm({
    title: t('servers.deleteTitle'),
    description: t('servers.deleteBody', { name: s.name }),
    confirmLabel: t('common.delete'),
    destructive: true,
  })
  if (!ok) return
  try {
    await servers.remove(s.id)
    ui.toast(t('servers.deleted'), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

async function move(s: Server, dir: -1 | 1) {
  try {
    await servers.move(s.id, dir)
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
    void servers.load()
  }
}

async function doImport() {
  try {
    const file = await openTextFile(['json', 'csv'])
    if (!file) return
    let parsed: Server[]
    try {
      parsed = parseServersFile(file.name, file.text)
    } catch (e) {
      ui.toast(`${t('servers.importFailed')} (${errorMessage(e)})`, 'error')
      return
    }
    const n = await servers.importMany(parsed)
    ui.toast(t('servers.imported', { n }), 'success')
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

async function doExport(format: ExportFormat) {
  try {
    const content = format === 'csv' ? serversToCsv(servers.list) : serversToJson(servers.list)
    const path = await saveFile(`servers-${fileStamp()}`, format, content)
    if (path) ui.toast(t('common.exported', { path }), 'success')
  } catch (e) {
    ui.toast(`${t('export.failed')}: ${errorMessage(e)}`, 'error')
  }
}

const isFirst = (s: Server, list: Server[]) => list[0]?.id === s.id
const isLast = (s: Server, list: Server[]) => list[list.length - 1]?.id === s.id
</script>

<template>
  <div class="mx-auto flex w-full max-w-5xl flex-col gap-5 p-4 medium:gap-6 medium:p-6">
    <div class="flex flex-wrap items-center gap-2">
      <div class="relative min-w-0 flex-1 basis-56">
        <Search class="pointer-events-none absolute top-1/2 left-5 size-[18px] -translate-y-1/2 text-on-surface-variant" />
        <Input v-model="query" type="search" class="pl-12" :placeholder="t('servers.searchPlaceholder')" :aria-label="t('common.search')" />
      </div>
      <Button @click="add">
        <Plus />
        {{ t('servers.add') }}
      </Button>
      <Button variant="outline" size="icon" :title="t('servers.importFile')" :aria-label="t('servers.importFile')" @click="doImport">
        <Upload />
      </Button>
      <Button
        variant="outline"
        size="icon"
        :disabled="!servers.list.length"
        :title="t('common.export')"
        :aria-label="t('common.export')"
        @click="exportOpen = true"
      >
        <Download />
      </Button>
    </div>

    <p v-if="servers.error" role="alert" class="flex gap-3 rounded-lg bg-surface-container px-6 py-4 font-mono text-xs">
      <span class="mt-1 size-2 shrink-0 rounded-full bg-accent-red" aria-hidden="true" />
      {{ servers.error }}
    </p>

    <EmptyState
      v-if="!servers.list.length && !servers.loading"
      :icon="ServerIcon"
      :title="t('servers.empty')"
      :hint="t('servers.emptyHint')"
    >
      <Button class="mt-3" variant="secondary" @click="doImport">
        <Upload />
        {{ t('servers.importFile') }}
      </Button>
    </EmptyState>
    <EmptyState v-else-if="servers.list.length && !filtered.length" :icon="Search" :title="t('servers.noMatch')" />

    <section v-for="[group, list] in grouped" :key="group || '__none'" class="flex flex-col gap-2">
      <h2 class="section-label flex items-center gap-2 px-2">
        {{ group || t('servers.noGroup') }}
        <span class="inline-flex h-5 items-center rounded-full bg-secondary px-1.5 font-mono text-xs font-normal tabular">{{ list.length }}</span>
      </h2>
      <ul class="overflow-hidden rounded-lg bg-surface-container">
        <li v-for="s in list" :key="s.id" class="flex items-center border-b border-outline-variant pr-1 last:border-b-0">
          <button
            type="button"
            class="state-layer flex min-h-[72px] min-w-0 flex-1 items-center gap-4 py-2 pl-4 text-left"
            @click="open(s)"
          >
            <span class="inline-flex size-10 shrink-0 items-center justify-center rounded-full bg-surface ring-1 ring-outline-variant">
              <ServerIcon class="size-[18px]" :stroke-width="1.7" />
            </span>
            <span class="flex min-w-0 flex-1 flex-col gap-0.5">
              <span class="flex w-full items-center gap-2">
                <span class="truncate text-base font-ui medium:text-sm">{{ s.name }}</span>
                <Badge v-for="tag in s.tags" :key="tag" variant="outline" class="hidden medium:inline-flex">{{ tag }}</Badge>
              </span>
              <span class="w-full truncate font-mono text-sm text-on-surface-variant medium:text-xs">
                {{ s.host }}<template v-if="s.port">:{{ s.port }}</template>
              </span>
              <span v-if="s.notes" class="line-clamp-1 w-full text-xs text-on-surface-variant">{{ s.notes }}</span>
            </span>
          </button>
          <div v-if="!query" class="flex shrink-0 flex-col medium:flex-row">
            <button
              type="button"
              class="state-layer tap inline-flex items-center justify-center rounded-full text-on-surface-variant hover:text-on-surface disabled:pointer-events-none disabled:opacity-30 medium:min-h-9 medium:min-w-9"
              :disabled="isFirst(s, list)"
              :aria-label="t('common.moveUp')"
              :title="t('common.moveUp')"
              @click="move(s, -1)"
            >
              <ArrowUp class="size-4" />
            </button>
            <button
              type="button"
              class="state-layer tap inline-flex items-center justify-center rounded-full text-on-surface-variant hover:text-on-surface disabled:pointer-events-none disabled:opacity-30 medium:min-h-9 medium:min-w-9"
              :disabled="isLast(s, list)"
              :aria-label="t('common.moveDown')"
              :title="t('common.moveDown')"
              @click="move(s, 1)"
            >
              <ArrowDown class="size-4" />
            </button>
          </div>
          <button
            type="button"
            class="state-layer tap inline-flex items-center justify-center rounded-full text-on-surface-variant hover:text-on-surface"
            :aria-label="t('common.more')"
            @click="open(s)"
          >
            <EllipsisVertical class="size-[18px]" />
          </button>
        </li>
      </ul>
    </section>

    <ServerFormDialog v-model:open="formOpen" :server="draft" />
    <ToolPickerSheet v-model:open="pickerOpen" :server="picked" @edit="edit" @delete="remove" />
    <ExportDialog v-model:open="exportOpen" :formats="['json', 'csv']" @pick="doExport" />
  </div>
</template>
