/**
 * File and clipboard helpers. Use Tauri plugins inside the app; fall back to
 * browser APIs when running under plain `vite` for UI work.
 */
import { open, save } from '@tauri-apps/plugin-dialog'
import { readTextFile, writeFile, writeTextFile } from '@tauri-apps/plugin-fs'
import { readText, writeText } from '@tauri-apps/plugin-clipboard-manager'
import { isTauri } from './ipc'

export type ExportFormat = 'txt' | 'csv' | 'pdf' | 'json'

const FILTERS: Record<ExportFormat, { name: string; extensions: string[] }> = {
  txt: { name: 'Text', extensions: ['txt'] },
  csv: { name: 'CSV', extensions: ['csv'] },
  pdf: { name: 'PDF', extensions: ['pdf'] },
  json: { name: 'JSON', extensions: ['json'] },
}

const MIME: Record<ExportFormat, string> = {
  txt: 'text/plain;charset=utf-8',
  csv: 'text/csv;charset=utf-8',
  pdf: 'application/pdf',
  json: 'application/json',
}

/**
 * Ask for a destination and write the file.
 * Returns the saved path, or null if the user cancelled the dialog.
 */
export async function saveFile(baseName: string, format: ExportFormat, content: string | Uint8Array): Promise<string | null> {
  const fileName = `${baseName}.${format}`
  if (!isTauri()) {
    const part: BlobPart = typeof content === 'string' ? content : (content.slice().buffer as ArrayBuffer)
    const blob = new Blob([part], { type: MIME[format] })
    const a = document.createElement('a')
    a.href = URL.createObjectURL(blob)
    a.download = fileName
    a.click()
    setTimeout(() => URL.revokeObjectURL(a.href), 2000)
    return fileName
  }
  const path = await save({ defaultPath: fileName, filters: [FILTERS[format]] })
  if (!path) return null
  if (typeof content === 'string') await writeTextFile(path, content)
  else await writeFile(path, content)
  return path
}

/** Pick a text file and return its contents, or null if cancelled. */
export async function openTextFile(formats: ExportFormat[]): Promise<{ name: string; text: string } | null> {
  if (!isTauri()) {
    return new Promise((resolve) => {
      const input = document.createElement('input')
      input.type = 'file'
      input.accept = formats.map((f) => `.${f}`).join(',')
      input.onchange = async () => {
        const f = input.files?.[0]
        resolve(f ? { name: f.name, text: await f.text() } : null)
      }
      input.oncancel = () => resolve(null)
      input.click()
    })
  }
  const picked = await open({
    multiple: false,
    directory: false,
    filters: [{ name: formats.map((f) => f.toUpperCase()).join(' / '), extensions: formats }],
  })
  if (!picked) return null
  const path = typeof picked === 'string' ? picked : String(picked)
  return { name: path, text: await readTextFile(path) }
}

export async function copyText(text: string): Promise<void> {
  if (isTauri()) return writeText(text)
  await navigator.clipboard.writeText(text)
}

export async function pasteText(): Promise<string> {
  if (isTauri()) return (await readText()) ?? ''
  return navigator.clipboard.readText()
}

/** Share via the system sheet when available; otherwise copy. Returns 'shared' | 'copied'. */
export async function shareText(title: string, text: string): Promise<'shared' | 'copied'> {
  const nav = navigator as Navigator & { share?: (d: ShareData) => Promise<void> }
  if (typeof nav.share === 'function') {
    try {
      await nav.share({ title, text })
      return 'shared'
    } catch (e) {
      if (e instanceof DOMException && e.name === 'AbortError') return 'shared'
    }
  }
  await copyText(text)
  return 'copied'
}

/**
 * Pick a private key file and return its text, or null if cancelled.
 * No extension filter: keys are usually named `id_ed25519`, `id_rsa`, ...
 */
export async function pickKeyFile(): Promise<string | null> {
  if (!isTauri()) {
    return new Promise((resolve) => {
      const input = document.createElement('input')
      input.type = 'file'
      input.onchange = async () => {
        const f = input.files?.[0]
        resolve(f ? await f.text() : null)
      }
      input.oncancel = () => resolve(null)
      input.click()
    })
  }
  const picked = await open({ multiple: false, directory: false })
  if (!picked) return null
  return readTextFile(String(picked))
}
