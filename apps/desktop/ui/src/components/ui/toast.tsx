import { X } from 'lucide-react'
import { Toast as ToastPrimitive } from 'radix-ui'
import { useSyncExternalStore } from 'react'
import { cn } from '@/lib/utils'
import { t } from '@/strings'

// Imperative toasts: `toast({ title })` from anywhere, rendered by <Toaster /> (Radix Toast:
// announced politely to screen readers, F8 jumps to the viewport, swipe or Esc dismisses).

export type ToastVariant = 'neutral' | 'success' | 'danger'

export interface ToastItem {
  id: number
  title: string
  description?: string
  variant?: ToastVariant
  /** One action button (e.g. «Открыть»); clicking it also closes the toast. */
  action?: { label: string; onClick: () => void }
  /** A second action, e.g. «Отменить» next to «Открыть». */
  action2?: { label: string; onClick: () => void }
  /** Milliseconds on screen (default: the Toaster's). */
  duration?: number
}

let items: ToastItem[] = []
let nextId = 1
const listeners = new Set<() => void>()
const emit = () => listeners.forEach((l) => l())

export function toast(item: Omit<ToastItem, 'id'>): number {
  const id = nextId++
  items = [...items, { ...item, id }].slice(-3)
  emit()
  return id
}

export function dismissToast(id: number) {
  items = items.filter((i) => i.id !== id)
  emit()
}

const subscribe = (l: () => void) => {
  listeners.add(l)
  return () => {
    listeners.delete(l)
  }
}
const snapshot = () => items

const VARIANT: Record<ToastVariant, string> = {
  neutral: '',
  success: 'border-success-border',
  danger: 'border-danger-border',
}

export function Toaster({ duration = 5000 }: { duration?: number }) {
  const list = useSyncExternalStore(subscribe, snapshot)
  return (
    <ToastPrimitive.Provider duration={duration} swipeDirection="right" label="Уведомления">
      {list.map((item) => (
        <ToastPrimitive.Root
          key={item.id}
          duration={item.duration}
          onOpenChange={(open) => {
            if (!open) dismissToast(item.id)
          }}
          className={cn(
            'grid grid-cols-[1fr_auto] items-start gap-x-3 rounded-md border border-line bg-raised px-4 py-3 text-fg shadow-1',
            'data-[state=open]:animate-in data-[state=open]:slide-in-from-right-4 data-[state=closed]:animate-out data-[state=closed]:fade-out-0',
            'data-[swipe=move]:translate-x-(--radix-toast-swipe-move-x) data-[swipe=end]:animate-out',
            VARIANT[item.variant ?? 'neutral'],
          )}
        >
          <ToastPrimitive.Title className="font-medium">{item.title}</ToastPrimitive.Title>
          <ToastPrimitive.Close
            aria-label={t.close}
            className="row-span-2 inline-flex size-5 items-center justify-center rounded-xs text-fg-2 hover:bg-hover hover:text-fg"
          >
            <X className="size-3.5" aria-hidden />
          </ToastPrimitive.Close>
          {item.description && (
            <ToastPrimitive.Description className="text-small text-fg-2">{item.description}</ToastPrimitive.Description>
          )}
          {(item.action || item.action2) && (
            <div className="mt-2 flex gap-2">
              {[item.action, item.action2].map(
                (a) =>
                  a && (
                    <ToastPrimitive.Action
                      key={a.label}
                      altText={a.label}
                      onClick={a.onClick}
                      className="inline-flex h-(--lh-size-control-sm) w-fit items-center rounded-sm border border-control bg-surface px-2 text-small font-medium text-fg hover:bg-hover"
                    >
                      {a.label}
                    </ToastPrimitive.Action>
                  ),
              )}
            </div>
          )}
        </ToastPrimitive.Root>
      ))}
      <ToastPrimitive.Viewport className="fixed right-0 bottom-0 z-(--lh-z-toast) m-0 flex w-96 max-w-full list-none flex-col gap-2 p-4 outline-none" />
    </ToastPrimitive.Provider>
  )
}
