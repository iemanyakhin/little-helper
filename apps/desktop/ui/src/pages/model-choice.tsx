import { useState, type FormEvent } from 'react'
import { useData } from '@/app/data'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { NativeSelect } from '@/components/ui/native-select'
import { invoke } from '@/lib/api'
import { commandError, defaultModelChoice } from '@/lib/chat/format'
import { t } from '@/strings'

/**
 * First-run default model (desktop-app "First-run default model"): usable models first, the
 * first one preselected; saved through the settings API. Also opened from the quick ask window.
 */
export function ModelChoiceDialog({ open, onOpenChange }: { open: boolean; onOpenChange: (o: boolean) => void }) {
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent>{open && <Choice close={() => onOpenChange(false)} />}</DialogContent>
    </Dialog>
  )
}

function Choice({ close }: { close: () => void }) {
  const { models, settings, setSettings } = useData()
  const { options, selected } = defaultModelChoice(models)
  const [value, setValue] = useState(settings.default_model || selected || options[0]?.value || '')
  const [status, setStatus] = useState(selected ? '' : t.noUsableModels)
  const save = async (e: FormEvent) => {
    e.preventDefault()
    if (!value) return
    try {
      setSettings(await invoke('set_default_model', { model: value }))
      close()
    } catch (err) {
      setStatus(commandError(err))
    }
  }
  return (
    <form onSubmit={save} className="contents">
      <DialogHeader>
        <DialogTitle>{t.chooseModelTitle}</DialogTitle>
        <DialogDescription>{t.chooseModelText}</DialogDescription>
      </DialogHeader>
      <NativeSelect aria-label={t.settingsDefaultModel} value={value} onChange={(e) => setValue(e.target.value)}>
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.usable ? o.label : `${o.label} (${t.keyState[o.key] ?? o.key})`}
          </option>
        ))}
      </NativeSelect>
      {status && (
        <p className="m-0 text-small text-fg-2" role="status">
          {status}
        </p>
      )}
      <DialogFooter>
        <Button type="button" variant="ghost" onClick={close}>
          {t.close}
        </Button>
        <Button type="submit" variant="primary" disabled={!options.length}>
          {t.save}
        </Button>
      </DialogFooter>
    </form>
  )
}
