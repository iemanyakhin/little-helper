import { Extended } from '@/app/mode'
import { UpdateServiceButton } from '@/components/lh/service-update'
import type { DaemonStatus } from '@/lib/api'
import { UPDATE_COMMAND } from '@/lib/compat'
import { ob } from '@/strings-onboarding'

// The running service is older than the app (add-api-compat-check, desktop-app "Outdated
// service"; change add-in-app-service-update): one banner over the shell with «Обновить службу»,
// and the same text and button in place of screens it cannot serve — no Terminal.

/** The banner over every screen while the service is outdated. */
export function OutdatedBanner({ missing, onUpdated }: { missing: string[]; onUpdated?: (s: DaemonStatus) => void }) {
  return (
    <div role="status" data-testid="outdated-banner" className="banner">
      <span className="dot warn" aria-hidden />
      <div className="what">
        <b>{ob.bannerTitle}</b> <span>{ob.bannerText(missing.length)}</span>
        <Extended>
          <span className="font-mono text-small">
            {' '}
            · {UPDATE_COMMAND} · missing: {missing.join(', ') || '—'}
          </span>
        </Extended>
      </div>
      <UpdateServiceButton onUpdated={onUpdated} />
    </div>
  )
}

/** In place of a screen whose feature the service lacks: the banner's text and button. */
export function OutdatedNotice({ title, onUpdated }: { title: string; onUpdated?: (s: DaemonStatus) => void }) {
  return (
    <div className="screen center">
      <div className="screen-head">
        <div className="min-w-0">
          <h1 className="t-title">{title}</h1>
        </div>
      </div>
      <section aria-labelledby="outdated-title" className="lh-card flex flex-col gap-3 p-5" data-testid="outdated-notice">
        <h2 id="outdated-title" className="t-section m-0">
          {ob.noticeTitle}
        </h2>
        <p className="m-0">{ob.noticeText}</p>
        <div>
          <UpdateServiceButton onUpdated={onUpdated} size="default" />
        </div>
      </section>
    </div>
  )
}
