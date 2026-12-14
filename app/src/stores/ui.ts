import { defineStore } from 'pinia'
import { ref } from 'vue'

export interface Toast {
  id: number
  message: string
  variant: 'default' | 'success' | 'error'
}

export interface ConfirmRequest {
  title: string
  description?: string
  /** shown verbatim in a monospace block (e.g. a command) */
  code?: string
  confirmLabel?: string
  cancelLabel?: string
  destructive?: boolean
  resolve: (ok: boolean) => void
}

let seq = 0

export const useUiStore = defineStore('ui', () => {
  const toasts = ref<Toast[]>([])
  const confirmReq = ref<ConfirmRequest | null>(null)
  const termsOpen = ref(false)

  function toast(message: string, variant: Toast['variant'] = 'default', ms = 3200) {
    const id = ++seq
    toasts.value.push({ id, message, variant })
    setTimeout(() => dismiss(id), variant === 'error' ? ms + 2500 : ms)
  }

  function dismiss(id: number) {
    toasts.value = toasts.value.filter((t) => t.id !== id)
  }

  function confirm(req: Omit<ConfirmRequest, 'resolve'>): Promise<boolean> {
    confirmReq.value?.resolve(false)
    return new Promise((resolve) => {
      confirmReq.value = { ...req, resolve }
    })
  }

  function settleConfirm(ok: boolean) {
    confirmReq.value?.resolve(ok)
    confirmReq.value = null
  }

  return { toasts, confirmReq, termsOpen, toast, dismiss, confirm, settleConfirm }
})
