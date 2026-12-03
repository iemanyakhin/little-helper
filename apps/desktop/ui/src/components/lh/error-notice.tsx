// The error block of change humane-error-texts: human text, one action, details in Extended.

import { Extended } from '@/app/mode'
import { Button } from '@/components/ui/button'
import { errorAction, type HumanError } from '@/lib/errors'

/** `[code] message` under a disclosure, in Extended mode only. */
export function ErrorDetails({ raw }: { raw: string }) {
  if (!raw) return null
  return (
    <Extended>
      <details className="text-small text-fg-2" data-testid="error-details">
        <summary className="cursor-pointer">Подробности для разработчика</summary>
        <pre className="m-0 mt-1 font-mono text-small break-words whitespace-pre-wrap">{raw}</pre>
      </details>
    </Extended>
  )
}

/**
 * One error: what happened, what to do, the main action as a button (or «Повторить» when
 * `onRetry` is given and the error has no other action), details in Extended mode.
 */
export function ErrorNotice({
  error,
  onRetry,
  className = '',
}: {
  error: HumanError
  onRetry?: () => void
  className?: string
}) {
  const action = errorAction(error.code)
  return (
    <div role="alert" className={`flex flex-col gap-1.5 ${className}`} data-testid="error-notice" data-code={error.code}>
      <p className="m-0 text-body">
        <span className="font-medium">{error.title}</span> {error.hint}
      </p>
      {(action || onRetry) && (
        <div className="flex gap-2">
          {action ? (
            <Button size="sm" onClick={() => (window.location.hash = action.hash)}>
              {action.label}
            </Button>
          ) : (
            <Button size="sm" onClick={onRetry}>
              Повторить
            </Button>
          )}
        </div>
      )}
      <ErrorDetails raw={error.raw} />
    </div>
  )
}
