import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { invoke, type DaemonStatus } from '@/lib/api'
import { describeError, type HumanError } from '@/lib/errors'
import { ErrorDetails } from '@/components/lh/error-notice'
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
  const [failure, setFailure] = useState<HumanError | null>(null)
  const start = async () => {
    setBusy(true)
    setFailure(null)
    try {
      onStarted(await invoke('install_service'))
    } catch (e) {
      setFailure(describeError(e))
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
        {failure && (
          <p className="m-0 text-body" role="alert" data-testid="service-failure">
            {t.serviceStartFailed} {failure.hint}
          </p>
        )}
        {(failure?.raw || error) && (
          // the raw reason (`connection refused`, the install error) only in Extended mode
          <div data-testid="service-error">
            <ErrorDetails raw={[error, failure?.raw].filter(Boolean).join('\n')} />
          </div>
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
