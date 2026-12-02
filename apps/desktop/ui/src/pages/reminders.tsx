import { Bell } from 'lucide-react'
import { useEffect, useState, type FormEvent } from 'react'
import { navigate } from '@/app/route'
import { ErrorLine, Section, useLoad } from '@/components/lh/page'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Popover, PopoverContent, PopoverTrigger } from '@/components/ui/popover'
import { toast } from '@/components/ui/toast'
import { invoke } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { momentText, REMINDER_EVENT, REVIEW_READY_EVENT, rm, UPCOMING, type Reminder } from '@/lib/reminders'
import { rv } from '@/lib/review'
import { listen } from '@/lib/tauri'

/**
 * Delivered reminders and a ready weekly review as in-app toasts (add-reminders 5.1,
 * add-tasks-weekly-review 4.2). The Rust side follows the daemon's SSE streams and also shows
 * the system notification; a late reminder says when it was due.
 */
export function useDaemonEvents() {
  useEffect(() => {
    const offReminder = listen(REMINDER_EVENT, (p) => {
      const r = p as Reminder
      toast({
        title: rm.toastTitle,
        description: r.late ? `${r.text} (${rm.late(r.due)})` : r.text,
        duration: 15_000,
      })
    })
    const offReview = listen(REVIEW_READY_EVENT, () =>
      toast({
        title: rv.ready,
        action: { label: rv.open, onClick: () => navigate({ page: 'review' }) },
        duration: 30_000,
      }),
    )
    return () => {
      offReminder()
      offReview()
    }
  }, [])
}

/** Upcoming reminders with cancel and the delivered ones (add-reminders 5.2). */
export function RemindersSection({ first = false }: { first?: boolean }) {
  const { data, setData, error, reload } = useLoad(async () => {
    const [upcoming, delivered] = await Promise.all([
      invoke('reminders_list', { status: UPCOMING, limit: 50 }),
      invoke('reminders_list', { status: 'delivered,briefed', limit: 10 }),
    ])
    // soonest first
    upcoming.sort((a, b) => (a.due < b.due ? -1 : 1))
    return { upcoming, delivered }
  })
  const [cancelError, setCancelError] = useState<string | null>(null)
  useEffect(() => listen(REMINDER_EVENT, () => reload()), [reload])

  const cancel = async (r: Reminder) => {
    setCancelError(null)
    try {
      await invoke('reminder_cancel', { id: r.id })
      setData((d) => d && { ...d, upcoming: d.upcoming.filter((x) => x.id !== r.id) })
      toast({ title: rm.cancelled })
    } catch (e) {
      setCancelError(commandError(e))
    }
  }

  return (
    <Section title={rm.title} first={first} data-testid="reminders">
      {(error || cancelError) && <ErrorLine text={(error || cancelError)!} />}
      {data && !data.upcoming.length && !data.delivered.length && <p className="m-0 text-fg-2">{rm.none}</p>}
      {data && data.upcoming.length > 0 && (
        <ul className="m-0 list-none p-0" aria-label={rm.upcoming}>
          {data.upcoming.map((r) => (
            <li key={r.id} className="reminder-row" data-testid="reminder">
              <span className="when">{momentText(r.held_until && r.status === 'held' ? r.held_until : r.due)}</span>
              <span className="text">
                {r.text}
                <span className="st"> · {rm.kind(r.kind)}</span>
                {r.status !== 'scheduled' && <span className="st"> · {rm.status(r)}</span>}
              </span>
              <Button size="sm" variant="ghost" aria-label={rm.cancelOf(r.text)} onClick={() => void cancel(r)}>
                {rm.cancel}
              </Button>
            </li>
          ))}
        </ul>
      )}
      {data && data.delivered.length > 0 && (
        <details className="mt-2">
          <summary className="text-small text-fg-2">
            {rm.history} ({data.delivered.length})
          </summary>
          <ul className="m-0 list-none p-0" aria-label={rm.history}>
            {data.delivered.map((r) => (
              <li key={r.id} className="reminder-row" data-testid="reminder-delivered">
                <span className="when">{momentText(r.delivered_at ?? r.due)}</span>
                <span className="text">
                  {r.text}
                  <span className="st"> · {rm.status(r)}</span>
                </span>
              </li>
            ))}
          </ul>
        </details>
      )}
    </Section>
  )
}

/** «Напомнить» on a task: a time phrase, resolved by the daemon's code (add-reminders 5.2). */
export function RemindButton({ title }: { title: string }) {
  const [open, setOpen] = useState(false)
  const [when, setWhen] = useState('')
  const [error, setError] = useState<string | null>(null)
  const submit = async (e: FormEvent) => {
    e.preventDefault()
    setError(null)
    try {
      const r = await invoke('reminder_add', { text: title, when })
      setOpen(false)
      setWhen('')
      toast({ title: rm.added(momentText(r.due)), description: r.text, variant: 'success' })
    } catch (x) {
      setError(commandError(x))
    }
  }
  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <Button size="icon" variant="ghost" className="size-6" aria-label={rm.remindOf(title)} title={rm.remind}>
          <Bell aria-hidden strokeWidth={1.5} className="size-3.5" />
        </Button>
      </PopoverTrigger>
      <PopoverContent align="end" className="w-80">
        <form className="stack" onSubmit={(e) => void submit(e)} aria-label={rm.remindOf(title)}>
          <label className="block">
            <span className="text-small font-medium">{rm.when}</span>
            <Input
              autoFocus
              value={when}
              onChange={(e) => setWhen(e.target.value)}
              placeholder={rm.whenPh}
              aria-describedby="remind-hint"
            />
          </label>
          <span id="remind-hint" className="text-small text-fg-2">
            {rm.whenHint}
          </span>
          {error && <ErrorLine text={error} />}
          <div className="btn-row">
            <Button type="submit" variant="primary" size="sm" disabled={!when.trim()}>
              {rm.add}
            </Button>
          </div>
        </form>
      </PopoverContent>
    </Popover>
  )
}
