// «Записать мысль…» and «Записать: …» in ⌘K (change quick-capture-field): the text goes to
// the Inbox as is; a toast offers «Открыть» and «Отменить» (deletes the fresh item).

import { navigate } from '@/app/route'
import { toast } from '@/components/ui/toast'
import { invoke, type InboxItem } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { t } from '@/strings'

/** How long the «Записано · Отменить» toast stays (ms). */
export const UNDO_TOAST_MS = 10_000

/** Capture `text`; returns the item, or null after showing the error. */
export async function captureText(text: string, onChange?: () => void): Promise<InboxItem | null> {
  const v = text.trim()
  if (!v) return null
  try {
    const it = await invoke('inbox_capture', { text: v })
    onChange?.()
    toast({
      title: t.captured,
      description: it.text,
      variant: 'success',
      duration: UNDO_TOAST_MS,
      action: { label: t.open, onClick: () => navigate({ page: 'inbox' }) },
      action2: {
        label: t.undo,
        onClick: () =>
          void invoke('inbox_delete', { id: it.id }).then(
            () => {
              onChange?.()
              toast({ title: t.captureUndone })
            },
            (e) => toast({ title: commandError(e), variant: 'danger' }),
          ),
      },
    })
    return it
  } catch (e) {
    toast({ title: commandError(e), variant: 'danger' })
    return null
  }
}
