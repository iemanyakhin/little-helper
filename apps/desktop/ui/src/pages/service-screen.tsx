import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { invoke, type DaemonStatus } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { t } from '@/strings'

/** The daemon is not reachable (desktop-app "Startup and service"): start it, or retry. */
export function ServiceScreen({
  error,
  onRetry,
  onStarted,
}: {
  error: string | null
  onRetry: () => void
  onStarted: (s: DaemonStatus) => void
}) {
  const [busy, setBusy] = useState(false)
  const [failure, setFailure] = useState<string | null>(null)
  const start = async () => {
    setBusy(true)
    setFailure(null)
    try {
      onStarted(await invoke('install_service'))
    } catch (e) {
      setFailure(commandError(e))
    } finally {
      setBusy(false)
    }
  }
  return (
    <main className="grid h-full place-items-center bg-app p-8">
      <section
        aria-labelledby="service-title"
        className="flex max-w-md flex-col gap-3 rounded-lg border border-line bg-surface p-6 shadow-1"
      >
        <h1 id="service-title" className="m-0 text-title font-semibold">
          {t.serviceTitle}
        </h1>
        <p className="m-0">{t.serviceText}</p>
        {(failure ?? error) && (
          <p className="m-0 font-mono text-small break-words text-fg-2" data-testid="service-error">
            {failure ?? error}
          </p>
        )}
        <div className="flex gap-2">
          <Button variant="primary" onClick={start} disabled={busy}>
            {busy ? t.serviceStarting : t.serviceStart}
          </Button>
          <Button onClick={onRetry} disabled={busy}>
            {t.retry}
          </Button>
        </div>
      </section>
    </main>
  )
}
