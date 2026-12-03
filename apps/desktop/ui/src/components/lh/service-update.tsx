import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { ErrorDetails } from '@/components/lh/error-notice'
import { invoke, type DaemonStatus } from '@/lib/api'
import { describeError, type HumanError } from '@/lib/errors'
import { UPDATE_STEPS, updateService, type UpdateStep } from '@/lib/onboarding'
import { ob } from '@/strings-onboarding'

// «Обновить службу» (change add-in-app-service-update; prototype v2 today.html): an own
// explanation before the macOS Keychain dialog, then the steps copy → restart → check, then the
// result. The update waits while a turn is running (it would be cut off by the restart).

type Phase =
  | { kind: 'before' }
  | { kind: 'waiting' }
  | { kind: 'updating'; step: number }
  | { kind: 'done'; version: string | null; changed: boolean }
  | { kind: 'failed'; error: HumanError }

const TURN_POLL_MS = 1000

/** Is a turn running in any thread right now. */
async function turnRunning(): Promise<boolean> {
  try {
    return (await invoke('list_threads')).some((th) => th.status === 'running')
  } catch {
    return false
  }
}

/** The explanation of the Keychain dialog, shown before it (wizard and update dialog). */
export function KeychainMock() {
  return (
    <div className="keychain-mock" aria-hidden="true">
      <span className="lock">
        <svg viewBox="0 0 16 16">
          <rect x="3" y="7" width="10" height="7" rx="1.5" />
          <path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2" />
        </svg>
      </span>
      <div>
        <b>{ob.keychainMock}</b>
        <div className="text-fg-2">{ob.keychainMockNote}</div>
        <div className="fake-btns">
          <span className="hl">{ob.keychainAllow}</span>
          <span>{ob.keychainDeny}</span>
          <span>{ob.keychainOnce}</span>
        </div>
      </div>
    </div>
  )
}

/** The steps list of the update (and of the install in the wizard). */
export function StepsList({ labels, current, testId }: { labels: readonly string[]; current: number; testId?: string }) {
  return (
    <ol className="steps-list" data-testid={testId} aria-live="polite">
      {labels.map((n, i) => {
        const state = current > i ? 'done' : current === i ? 'run' : 'wait'
        return (
          <li key={n} className={state} aria-current={state === 'run' ? 'step' : undefined}>
            <span className="st" aria-hidden>
              {state === 'done' ? '✓' : ''}
            </span>
            {n}
          </li>
        )
      })}
    </ol>
  )
}

/**
 * The «Обновить службу» button and its dialog. `onUpdated` gets the health after a successful
 * update (the app re-checks compatibility and drops the banner).
 */
export function UpdateServiceButton({
  onUpdated,
  size = 'sm',
}: {
  onUpdated?: (s: DaemonStatus) => void
  size?: 'sm' | 'default'
}) {
  const [phase, setPhase] = useState<Phase | null>(null)
  const [result, setResult] = useState<DaemonStatus | null>(null)

  const run = async () => {
    if (await turnRunning()) {
      setPhase({ kind: 'waiting' })
      while (await turnRunning()) await new Promise((r) => setTimeout(r, TURN_POLL_MS))
    }
    setPhase({ kind: 'updating', step: 0 })
    try {
      const u = await updateService((s: UpdateStep) =>
        setPhase({ kind: 'updating', step: Math.max(0, UPDATE_STEPS.indexOf(s)) }),
      )
      setResult(u.status)
      setPhase({ kind: 'done', version: u.status.version ?? null, changed: u.changed })
    } catch (e) {
      setPhase({ kind: 'failed', error: describeError(e) })
    }
  }

  const close = () => {
    const done = phase?.kind === 'done'
    setPhase(null)
    if (done && result) onUpdated?.(result)
  }
  const busy = phase?.kind === 'updating' || phase?.kind === 'waiting'

  return (
    <>
      <Button variant="primary" size={size} onClick={() => setPhase({ kind: 'before' })}>
        {ob.update}
      </Button>
      <Dialog open={phase !== null} onOpenChange={(o) => !o && !busy && close()}>
        <DialogContent showCloseButton={!busy} data-testid="update-dialog">
          {phase?.kind === 'before' && (
            <>
              <DialogHeader>
                <DialogTitle>{ob.beforeTitle}</DialogTitle>
                <DialogDescription>{ob.beforeText}</DialogDescription>
              </DialogHeader>
              <KeychainMock />
              <p className="m-0 text-small text-fg-2">{ob.beforeNote}</p>
              <DialogFooter>
                <Button variant="ghost" onClick={close}>
                  {ob.updateLater}
                </Button>
                <Button variant="primary" onClick={() => void run()}>
                  {ob.updateContinue}
                </Button>
              </DialogFooter>
            </>
          )}
          {phase?.kind === 'waiting' && (
            <>
              <DialogHeader>
                <DialogTitle>{ob.updatingTitle}</DialogTitle>
                <DialogDescription>{ob.beforeWaitTurn}</DialogDescription>
              </DialogHeader>
              <p className="m-0 text-fg-2" role="status">
                {ob.waitingTurn}
              </p>
            </>
          )}
          {phase?.kind === 'updating' && (
            <>
              <DialogHeader>
                <DialogTitle>{ob.updatingTitle}</DialogTitle>
                <DialogDescription>{ob.updateKeychainNow}</DialogDescription>
              </DialogHeader>
              <StepsList labels={UPDATE_STEPS.map((s) => ob.updateSteps[s])} current={phase.step} testId="update-steps" />
              <DialogFooter>
                <Button variant="ghost" disabled>
                  {ob.updateDontClose}
                </Button>
              </DialogFooter>
            </>
          )}
          {phase?.kind === 'done' && (
            <>
              <DialogHeader>
                <DialogTitle>{phase.changed ? ob.updatedTitle(phase.version ?? '') : ob.unchangedTitle}</DialogTitle>
                <DialogDescription>{phase.changed ? ob.updatedText : ob.unchangedText}</DialogDescription>
              </DialogHeader>
              <StepsList labels={UPDATE_STEPS.map((s) => ob.updateSteps[s])} current={UPDATE_STEPS.length} />
              <DialogFooter>
                <Button variant="primary" onClick={close}>
                  {ob.updateDone}
                </Button>
              </DialogFooter>
            </>
          )}
          {phase?.kind === 'failed' && (
            <>
              <DialogHeader>
                <DialogTitle>{ob.updateFailed}</DialogTitle>
                <DialogDescription>{phase.error.hint}</DialogDescription>
              </DialogHeader>
              {phase.error.raw && <ErrorDetails raw={phase.error.raw} />}
              <DialogFooter>
                <Button variant="ghost" onClick={close}>
                  {ob.close}
                </Button>
                <Button variant="primary" onClick={() => void run()}>
                  {ob.signInRetry}
                </Button>
              </DialogFooter>
            </>
          )}
        </DialogContent>
      </Dialog>
    </>
  )
}
