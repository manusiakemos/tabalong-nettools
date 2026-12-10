<script setup lang="ts">
import { computed, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { Channel } from '@tauri-apps/api/core'
import { open as openDialog, save as saveDialog } from '@tauri-apps/plugin-dialog'
import {
  ArrowUp,
  CircleCheck,
  CircleX,
  Download,
  EllipsisVertical,
  File as FileIcon,
  FileSymlink,
  Folder,
  FolderPlus,
  House,
  LoaderCircle,
  Pencil,
  RefreshCw,
  Trash2,
  Upload,
  X,
} from 'lucide-vue-next'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Progress } from '@/components/ui/progress'
import { Dialog, DialogContent, DialogFooter, DialogHeader, DialogTitle, DialogDescription } from '@/components/ui/dialog'
import { Sheet, SheetContent, DialogTitle as SheetTitle, DialogDescription as SheetDescription } from '@/components/ui/sheet'
import EmptyState from '@/components/EmptyState.vue'
import ListItem from '@/components/ListItem.vue'
import {
  sftpCancel,
  sftpDownload,
  sftpHome,
  sftpList,
  sftpMkdir,
  sftpRemove,
  sftpRename,
  sftpUpload,
  type FinishStatus,
  type SftpEntry,
  type TransferEvent,
} from '@/lib/ipc'
import { errorMessage, fmtBytes, fmtDateTime } from '@/lib/format'
import { useUiStore } from '@/stores/ui'
import { useWindowClass } from '@/composables/useWindowClass'

/**
 * SFTP file browser on top of a running `ssh` task (docs/ipc.md "SFTP").
 * Compact: list rows + action bottom sheet. Medium+: table with inline actions.
 */
const props = defineProps<{ taskId: string | null; active: boolean }>()
const { t } = useI18n()
const ui = useUiStore()
const { compact } = useWindowClass()

const path = ref('')
const home = ref('')
const entries = ref<SftpEntry[]>([])
const loading = ref(false)
const listError = ref<string | null>(null)

// ---------- paths (POSIX, as SFTP uses) ----------

function join(dir: string, name: string) {
  return dir.endsWith('/') ? `${dir}${name}` : `${dir}/${name}`
}
function parent(p: string) {
  if (!p || p === '/') return '/'
  const trimmed = p.replace(/\/+$/, '')
  const i = trimmed.lastIndexOf('/')
  return i <= 0 ? '/' : trimmed.slice(0, i)
}
/** Last segment of a local path or a content:// URI. */
function localName(p: string) {
  let s = p
  try {
    s = decodeURIComponent(p)
  } catch {
    /* keep raw */
  }
  const parts = s.split(/[/\\:]/).filter(Boolean)
  return parts[parts.length - 1] || 'upload'
}

const crumbs = computed(() => {
  const p = path.value
  if (!p) return []
  const out = [{ label: '/', path: '/' }]
  let acc = ''
  for (const seg of p.split('/').filter(Boolean)) {
    acc += `/${seg}`
    out.push({ label: seg, path: acc })
  }
  return out
})

// ---------- listing ----------

async function load(p: string) {
  if (!props.taskId) return
  loading.value = true
  listError.value = null
  try {
    entries.value = await sftpList(props.taskId, p)
    path.value = p
  } catch (e) {
    listError.value = errorMessage(e)
  } finally {
    loading.value = false
  }
}

async function openHome() {
  if (!props.taskId) return
  try {
    home.value = await sftpHome(props.taskId)
    await load(home.value)
  } catch (e) {
    listError.value = errorMessage(e)
  }
}

watch(
  () => [props.active, props.taskId] as const,
  ([active, id], old) => {
    if (active && id && (id !== old?.[1] || !path.value)) {
      entries.value = []
      path.value = ''
      void openHome()
    }
    if (!active) sheetEntry.value = null
  },
  { immediate: true },
)

function openEntry(e: SftpEntry) {
  // Symlinks may point at a folder: try listing; sftp_list reports a clear error otherwise.
  if (e.kind === 'dir' || e.kind === 'symlink') void load(e.path)
  else sheetEntry.value = e
}

const kindIcon = (e: SftpEntry) => (e.kind === 'dir' ? Folder : e.kind === 'symlink' ? FileSymlink : FileIcon)
const sizeText = (e: SftpEntry) => (e.kind === 'dir' ? '-' : fmtBytes(e.size))
const dateText = (e: SftpEntry) => (e.modified ? fmtDateTime(e.modified) : '-')

// ---------- name prompt (new folder / rename) ----------

const nameDialog = reactive({ open: false, mode: 'mkdir' as 'mkdir' | 'rename', value: '', entry: null as SftpEntry | null, busy: false })
const nameValid = computed(() => {
  const v = nameDialog.value.trim()
  return v.length > 0 && !v.includes('/') && v !== '.' && v !== '..'
})

function askMkdir() {
  Object.assign(nameDialog, { open: true, mode: 'mkdir', value: '', entry: null })
}
function askRename(e: SftpEntry) {
  sheetEntry.value = null
  Object.assign(nameDialog, { open: true, mode: 'rename', value: e.name, entry: e })
}

async function submitName() {
  if (!props.taskId || !nameValid.value) return
  const name = nameDialog.value.trim()
  nameDialog.busy = true
  try {
    if (nameDialog.mode === 'mkdir') {
      await sftpMkdir(props.taskId, join(path.value, name))
      ui.toast(t('sftp.created'), 'success')
    } else if (nameDialog.entry) {
      await sftpRename(props.taskId, nameDialog.entry.path, join(parent(nameDialog.entry.path), name))
      ui.toast(t('sftp.renamed'), 'success')
    }
    nameDialog.open = false
    await load(path.value)
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  } finally {
    nameDialog.busy = false
  }
}

async function remove(e: SftpEntry) {
  sheetEntry.value = null
  if (!props.taskId) return
  const ok = await ui.confirm({
    title: t('sftp.deleteTitle', { name: e.name }),
    description: e.kind === 'dir' ? t('sftp.deleteDirBody') : t('sftp.deleteFileBody'),
    confirmLabel: t('sftp.delete'),
    destructive: true,
  })
  if (!ok) return
  try {
    await sftpRemove(props.taskId, e.path, e.kind === 'dir')
    ui.toast(t('sftp.deleted'), 'success')
    await load(path.value)
  } catch (err) {
    // e.g. "directory not empty": show the backend message as is
    ui.toast(errorMessage(err), 'error')
  }
}

// ---------- transfers ----------

interface TransferRow {
  key: number
  transferId: string | null
  direction: 'down' | 'up'
  name: string
  done: number
  total: number
  status: FinishStatus | 'running'
  error: string | null
  /** upload target dir, refreshed when it finishes */
  dir: string
}

const transfers = ref<TransferRow[]>([])
let seq = 0

function track(direction: 'down' | 'up', name: string): { row: TransferRow; channel: Channel<TransferEvent> } {
  const row = reactive<TransferRow>({
    key: ++seq,
    transferId: null,
    direction,
    name,
    done: 0,
    total: 0,
    status: 'running',
    error: null,
    dir: path.value,
  })
  transfers.value = [row, ...transfers.value]
  const channel = new Channel<TransferEvent>()
  channel.onmessage = (ev) => {
    row.transferId ??= ev.transferId
    if (ev.type === 'progress') {
      row.done = ev.done
      row.total = ev.total
    } else {
      row.status = ev.status
      row.error = ev.error ?? null
      if (ev.status === 'ok' && row.total) row.done = row.total
      if (ev.status === 'ok' && row.direction === 'up' && row.dir === path.value) void load(path.value)
      if (ev.status === 'error') ui.toast(`${row.name}: ${row.error ?? t('sftp.transferFailed')}`, 'error')
    }
  }
  return { row, channel }
}

async function download(e: SftpEntry) {
  sheetEntry.value = null
  if (!props.taskId) return
  try {
    const localPath = await saveDialog({ defaultPath: e.name })
    if (!localPath) return
    const { row, channel } = track('down', e.name)
    try {
      row.transferId = await sftpDownload(props.taskId, e.path, localPath, channel)
    } catch (err) {
      row.status = 'error'
      row.error = errorMessage(err)
    }
  } catch (err) {
    ui.toast(errorMessage(err), 'error')
  }
}

async function upload() {
  if (!props.taskId) return
  try {
    const picked = await openDialog({ multiple: false, directory: false })
    if (!picked) return
    const localPath = String(picked)
    const name = localName(localPath)
    // The backend truncates an existing file: confirm first.
    const existing = entries.value.find((e) => e.name === name)
    if (existing) {
      const ok = await ui.confirm({
        title: t('sftp.overwriteTitle', { name }),
        description: t('sftp.overwriteBody'),
        confirmLabel: t('sftp.overwrite'),
        destructive: true,
      })
      if (!ok) return
    }
    const { row, channel } = track('up', name)
    try {
      row.transferId = await sftpUpload(props.taskId, localPath, join(path.value, name), channel)
    } catch (err) {
      row.status = 'error'
      row.error = errorMessage(err)
    }
  } catch (err) {
    ui.toast(errorMessage(err), 'error')
  }
}

async function cancel(row: TransferRow) {
  if (!row.transferId) return
  try {
    await sftpCancel(row.transferId)
  } catch (e) {
    ui.toast(errorMessage(e), 'error')
  }
}

const finishedCount = computed(() => transfers.value.filter((r) => r.status !== 'running').length)
function clearFinished() {
  transfers.value = transfers.value.filter((r) => r.status === 'running')
}
const pct = (r: TransferRow) => (r.total > 0 ? Math.min(100, (r.done / r.total) * 100) : r.status === 'ok' ? 100 : 0)

// ---------- compact action sheet ----------

const sheetEntry = ref<SftpEntry | null>(null)
const sheetOpen = computed({
  get: () => !!sheetEntry.value,
  set: (v) => {
    if (!v) sheetEntry.value = null
  },
})

const iconBtn =
  'state-layer tap inline-flex items-center justify-center rounded-full text-on-surface-variant hover:text-on-surface disabled:pointer-events-none disabled:opacity-40 medium:min-h-9 medium:min-w-9'
</script>

<template>
  <div class="flex min-h-0 flex-1 flex-col gap-4">
    <EmptyState v-if="!active" :icon="Folder" :title="t('sftp.notConnected')" />

    <template v-else>
      <!-- Toolbar + breadcrumb -->
      <section class="flex flex-col gap-3 rounded-lg bg-surface-container p-3 medium:p-4">
        <div class="flex flex-wrap items-center gap-1">
          <button type="button" :class="iconBtn" :disabled="!path || path === '/'" :title="t('sftp.up')" :aria-label="t('sftp.up')" @click="load(parent(path))">
            <ArrowUp class="size-[18px]" />
          </button>
          <button type="button" :class="iconBtn" :disabled="!home" :title="t('sftp.home')" :aria-label="t('sftp.home')" @click="load(home)">
            <House class="size-[18px]" />
          </button>
          <button type="button" :class="iconBtn" :disabled="!path" :title="t('sftp.refresh')" :aria-label="t('sftp.refresh')" @click="load(path)">
            <RefreshCw class="size-[18px]" :class="loading ? 'animate-spin' : ''" />
          </button>
          <div class="ml-auto flex items-center gap-2">
            <Button size="sm" variant="secondary" :disabled="!path" @click="askMkdir">
              <FolderPlus />
              <span class="hidden min-[420px]:inline">{{ t('sftp.newFolder') }}</span>
            </Button>
            <Button size="sm" :disabled="!path" @click="upload">
              <Upload />
              {{ t('sftp.upload') }}
            </Button>
          </div>
        </div>
        <nav class="-mx-1 flex items-center overflow-x-auto px-1 font-mono text-sm" :aria-label="t('sftp.home')">
          <template v-for="(c, i) in crumbs" :key="c.path">
            <span v-if="i > 1" class="px-0.5 text-on-surface-variant/60" aria-hidden="true">/</span>
            <button
              type="button"
              class="state-layer shrink-0 rounded-full px-2 py-1 whitespace-nowrap"
              :class="i === crumbs.length - 1 ? 'font-medium text-on-surface' : 'text-on-surface-variant hover:text-on-surface'"
              :aria-current="i === crumbs.length - 1 ? 'location' : undefined"
              @click="load(c.path)"
            >
              {{ c.label }}
            </button>
          </template>
        </nav>
      </section>

      <p v-if="listError" role="alert" class="flex gap-3 rounded-lg bg-surface-container px-6 py-4 text-sm">
        <span class="mt-1.5 size-2 shrink-0 rounded-full bg-accent-red" aria-hidden="true" />
        <span class="font-mono text-xs break-words">{{ listError }}</span>
      </p>

      <!-- Listing -->
      <section class="overflow-hidden rounded-lg bg-surface-container">
        <div v-if="loading && !entries.length" class="flex items-center gap-2 px-6 py-8 text-sm text-on-surface-variant">
          <LoaderCircle class="size-4 animate-spin" />
          {{ t('sftp.loading') }}
        </div>
        <EmptyState v-else-if="!entries.length && path" :icon="Folder" :title="t('sftp.empty')" />

        <!-- Compact: list rows -->
        <ul v-else-if="compact" class="max-h-[60vh] overflow-y-auto">
          <li v-for="e in entries" :key="e.path" class="flex items-center border-b border-outline-variant pr-1 last:border-b-0">
            <ListItem
              as="button"
              :icon="kindIcon(e)"
              :headline="e.name"
              :supporting="e.kind === 'dir' ? `${e.permissions} · ${dateText(e)}` : `${sizeText(e)} · ${dateText(e)}`"
              class="min-w-0 flex-1 pr-1"
              @click="openEntry(e)"
            />
            <button type="button" :class="iconBtn" :aria-label="t('sftp.actions', { name: e.name })" @click="sheetEntry = e">
              <EllipsisVertical class="size-[18px]" />
            </button>
          </li>
        </ul>

        <!-- Medium+: table -->
        <div v-else class="max-h-[60vh] overflow-auto">
          <table class="w-full border-collapse text-sm">
            <thead>
              <tr class="text-left text-xs text-on-surface-variant">
                <th class="sticky top-0 z-[1] bg-surface-container px-4 py-3 font-medium">{{ t('sftp.name') }}</th>
                <th class="sticky top-0 z-[1] w-28 bg-surface-container px-4 py-3 text-right font-medium">{{ t('sftp.size') }}</th>
                <th class="sticky top-0 z-[1] w-48 bg-surface-container px-4 py-3 font-medium">{{ t('sftp.modified') }}</th>
                <th class="sticky top-0 z-[1] w-32 bg-surface-container px-4 py-3 font-medium">{{ t('sftp.permissions') }}</th>
                <th class="sticky top-0 z-[1] w-32 bg-surface-container px-2 py-3"><span class="sr-only">{{ t('sftp.actions', { name: '' }) }}</span></th>
              </tr>
            </thead>
            <tbody>
              <tr
                v-for="e in entries"
                :key="e.path"
                class="group border-t border-outline-variant transition-colors duration-150 ease-out-quad hover:bg-state-hover"
              >
                <td class="px-4 py-1.5">
                  <button
                    type="button"
                    class="flex min-h-9 w-full min-w-0 items-center gap-3 text-left"
                    :class="e.kind === 'file' || e.kind === 'other' ? 'cursor-default' : ''"
                    @click="e.kind === 'dir' || e.kind === 'symlink' ? openEntry(e) : undefined"
                  >
                    <component :is="kindIcon(e)" class="size-[18px] shrink-0 text-on-surface-variant" :stroke-width="1.7" />
                    <span class="truncate" :class="e.kind === 'dir' ? 'font-ui' : ''">{{ e.name }}</span>
                  </button>
                </td>
                <td class="px-4 py-1.5 text-right font-mono text-xs tabular text-on-surface-variant">{{ sizeText(e) }}</td>
                <td class="px-4 py-1.5 text-xs tabular text-on-surface-variant">{{ dateText(e) }}</td>
                <td class="px-4 py-1.5 font-mono text-xs text-on-surface-variant">{{ e.permissions }}</td>
                <td class="px-2 py-1">
                  <div class="flex justify-end opacity-70 group-hover:opacity-100">
                    <button v-if="e.kind !== 'dir'" type="button" :class="iconBtn" :title="t('sftp.download')" :aria-label="`${t('sftp.download')} ${e.name}`" @click="download(e)">
                      <Download class="size-4" />
                    </button>
                    <button type="button" :class="iconBtn" :title="t('sftp.rename')" :aria-label="`${t('sftp.rename')} ${e.name}`" @click="askRename(e)">
                      <Pencil class="size-4" />
                    </button>
                    <button type="button" :class="iconBtn" :title="t('sftp.delete')" :aria-label="`${t('sftp.delete')} ${e.name}`" @click="remove(e)">
                      <Trash2 class="size-4" />
                    </button>
                  </div>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
    </template>

    <!-- Transfers -->
    <section v-if="transfers.length" class="flex flex-col gap-1 rounded-lg bg-surface-container pb-2">
      <header class="flex min-h-12 items-center gap-3 px-6 pt-2">
        <h3 class="section-label">{{ t('sftp.transfers') }}</h3>
        <Button v-if="finishedCount" size="sm" variant="ghost" class="ml-auto -mr-3" @click="clearFinished">{{ t('sftp.clearDone') }}</Button>
      </header>
      <ul class="flex flex-col">
        <li v-for="r in transfers" :key="r.key" class="flex items-center gap-4 px-6 py-2.5">
          <component
            :is="r.direction === 'down' ? Download : Upload"
            class="size-[18px] shrink-0 text-on-surface-variant"
            :stroke-width="1.7"
          />
          <div class="flex min-w-0 flex-1 flex-col gap-1.5">
            <div class="flex items-baseline gap-3 text-sm">
              <span class="min-w-0 flex-1 truncate">{{ r.name }}</span>
              <span class="shrink-0 font-mono text-xs tabular text-on-surface-variant">
                {{ fmtBytes(r.done) }}<template v-if="r.total"> / {{ fmtBytes(r.total) }}</template>
              </span>
            </div>
            <Progress v-if="r.status === 'running'" :model-value="pct(r)" />
            <p v-else class="flex items-center gap-1.5 text-xs" :class="r.status === 'error' ? 'text-error' : 'text-on-surface-variant'">
              <CircleCheck v-if="r.status === 'ok'" class="size-3.5 text-accent-green" />
              <CircleX v-else-if="r.status === 'error'" class="size-3.5" />
              {{
                r.status === 'ok'
                  ? t('sftp.transferDone')
                  : r.status === 'cancelled'
                    ? t('sftp.transferCancelled')
                    : `${t('sftp.transferFailed')}${r.error ? `: ${r.error}` : ''}`
              }}
            </p>
          </div>
          <button
            v-if="r.status === 'running'"
            type="button"
            :class="iconBtn"
            :disabled="!r.transferId"
            :title="t('sftp.cancelTransfer')"
            :aria-label="t('sftp.cancelTransfer')"
            @click="cancel(r)"
          >
            <X class="size-[18px]" />
          </button>
        </li>
      </ul>
    </section>

    <!-- Compact action sheet -->
    <Sheet v-model:open="sheetOpen">
      <SheetContent side="bottom">
        <div v-if="sheetEntry" class="flex flex-col gap-1 px-2">
          <SheetTitle class="text-lg break-all">{{ sheetEntry.name }}</SheetTitle>
          <SheetDescription class="font-mono text-xs">
            {{ t(`sftp.kind.${sheetEntry.kind}`) }} · {{ sizeText(sheetEntry) }} · {{ sheetEntry.permissions }}
          </SheetDescription>
        </div>
        <ul v-if="sheetEntry" class="-mx-2">
          <li v-if="sheetEntry.kind === 'dir' || sheetEntry.kind === 'symlink'">
            <ListItem as="button" :icon="Folder" :headline="sheetEntry.name" tone="muted" @click="load(sheetEntry.path), (sheetEntry = null)" />
          </li>
          <li v-if="sheetEntry.kind !== 'dir'">
            <ListItem as="button" :icon="Download" :headline="t('sftp.download')" @click="download(sheetEntry)" />
          </li>
          <li><ListItem as="button" :icon="Pencil" :headline="t('sftp.rename')" @click="askRename(sheetEntry)" /></li>
          <li><ListItem as="button" :icon="Trash2" :headline="t('sftp.delete')" @click="remove(sheetEntry)" /></li>
        </ul>
      </SheetContent>
    </Sheet>

    <!-- New folder / rename -->
    <Dialog v-model:open="nameDialog.open">
      <DialogContent class="max-w-sm">
        <DialogHeader>
          <DialogTitle>{{ nameDialog.mode === 'mkdir' ? t('sftp.newFolder') : t('sftp.renameTitle') }}</DialogTitle>
          <DialogDescription class="font-mono text-xs break-all">{{ nameDialog.mode === 'mkdir' ? path : nameDialog.entry?.path }}</DialogDescription>
        </DialogHeader>
        <form id="sftp-name" class="flex flex-col gap-2" @submit.prevent="submitName">
          <Input
            v-model="nameDialog.value"
            class="font-mono"
            :aria-label="nameDialog.mode === 'mkdir' ? t('sftp.folderName') : t('sftp.newName')"
            autocapitalize="off"
            autocorrect="off"
            spellcheck="false"
            autofocus
          />
          <p v-if="nameDialog.value && !nameValid" class="px-5 text-xs text-error">{{ t('sftp.nameInvalid') }}</p>
        </form>
        <DialogFooter>
          <Button variant="outline" @click="nameDialog.open = false">{{ t('common.cancel') }}</Button>
          <Button type="submit" form="sftp-name" :disabled="!nameValid || nameDialog.busy">{{ t('common.save') }}</Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  </div>
</template>
