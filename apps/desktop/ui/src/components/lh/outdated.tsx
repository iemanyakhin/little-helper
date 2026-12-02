import { Button } from '@/components/ui/button'
import { toast } from '@/components/ui/toast'
import { UPDATE_COMMAND } from '@/lib/compat'
import { t } from '@/strings'

// The running service is older than the app (add-api-compat-check, desktop-app "Outdated
// service"): one banner over the shell, and the same hint in place of screens it cannot serve.

async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    // WebKit without clipboard permission: the old way, inside the click
    const area = document.createElement('textarea')
    area.value = text
    area.setAttribute('readonly', '')
    area.style.position = 'fixed'
    area.style.opacity = '0'
    document.body.append(area)
    area.select()
    const ok = document.execCommand?.('copy') ?? false
    area.remove()
    return ok
  }
}

function CopyCommand() {
  const copy = async () => toast({ title: (await copyText(UPDATE_COMMAND)) ? t.copied : t.copyFailed })
  return (
    <Button size="sm" onClick={() => void copy()} aria-label={`${t.copyCommand}: ${UPDATE_COMMAND}`}>
      {t.copyCommand}
    </Button>
  )
}

/** The banner over every screen while the service is outdated. */
export function OutdatedBanner() {
  return (
    <div
      role="status"
      data-testid="outdated-banner"
      className="flex items-center gap-3 border-b border-warning-border bg-warning-bg px-6 py-2 text-body text-warning-fg"
    >
      <span className="min-w-0 flex-1">{t.serviceOutdated}</span>
      <CopyCommand />
    </div>
  )
}

/** In place of a screen whose feature the service lacks. */
export function OutdatedNotice({ title }: { title: string }) {
  return (
    <div className="screen center">
      <div className="screen-head">
        <div className="min-w-0">
          <h1 className="t-title">{title}</h1>
        </div>
      </div>
      <section aria-labelledby="outdated-title" className="lh-card flex flex-col gap-3 p-5" data-testid="outdated-notice">
        <h2 id="outdated-title" className="t-section m-0">
          {t.serviceOutdatedTitle}
        </h2>
        <p className="m-0">{t.serviceOutdatedText}</p>
        <div className="flex items-center gap-3">
          <code className="rounded-xs bg-inset px-2 py-1 font-mono text-body text-fg">{UPDATE_COMMAND}</code>
          <CopyCommand />
        </div>
      </section>
    </div>
  )
}
