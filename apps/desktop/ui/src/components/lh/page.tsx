import { useCallback, useEffect, useState, type ComponentProps, type ReactNode } from 'react'
import { commandError } from '@/lib/chat/format'
import { cn } from '@/lib/utils'

// Building blocks of the add-ui-modes screens: a page frame, a data table, an error line and
// a loader hook with reload.

export function Page({
  title,
  lead,
  actions,
  wide = false,
  children,
}: {
  title: string
  lead?: ReactNode
  actions?: ReactNode
  /** A wide screen (tables): left-aligned up to 1080 px; otherwise centred at the content width. */
  wide?: boolean
  children: ReactNode
}) {
  return (
    <div className={cn('screen', wide ? 'wide' : 'center')}>
      <div className="screen-head">
        <div className="min-w-0">
          <h1 className="t-title">{title}</h1>
          {lead && <p className="lead">{lead}</p>}
        </div>
        {actions && <div className="btn-row">{actions}</div>}
      </div>
      <div className="flex flex-col gap-4">{children}</div>
    </div>
  )
}

/** A screen section (prototype `.section`): a 13 px semibold heading, a muted note or a link on the right. */
export function Section({
  title,
  lead,
  aside,
  children,
  className,
  first = false,
  ...props
}: { title: string; lead?: ReactNode; aside?: ReactNode; first?: boolean } & ComponentProps<'section'>) {
  return (
    <section aria-label={title} className={cn(!first && 'section', className)} {...props}>
      <div className="section-head">
        <h2 className="t-section">{title}</h2>
        {aside && <span className="text-small text-fg-2">{aside}</span>}
      </div>
      {lead && <p className="-mt-1 mb-2 text-small text-fg-2">{lead}</p>}
      {children}
    </section>
  )
}

export function Table({ className, ...props }: ComponentProps<'table'>) {
  return (
    <div className="table-wrap">
      <table className={cn('data', className)} {...props} />
    </div>
  )
}

export function Th({ className, num, ...props }: ComponentProps<'th'> & { num?: boolean }) {
  return <th scope="col" className={cn(num && 'r', className)} {...props} />
}

export function Td({ className, num, ...props }: ComponentProps<'td'> & { num?: boolean }) {
  return <td className={cn(num && 'r', className)} {...props} />
}

export function ErrorLine({ text }: { text: string }) {
  return (
    <p role="alert" className="m-0 py-1 text-small text-danger-fg">
      {text}
    </p>
  )
}

export function Empty({ children }: { children: ReactNode }) {
  return <p className="lh-card m-0 px-4 py-8 text-center text-fg-2">{children}</p>
}

/** Load data with `load` (again when `key` changes); `reload` runs it again. */
export function useLoad<T>(load: () => Promise<T>, key: unknown = null) {
  const [data, setData] = useState<T | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [tick, setTick] = useState(0)
  useEffect(() => {
    let live = true
    load().then(
      (d) => {
        if (!live) return
        setData(d)
        setError(null)
      },
      (e) => live && setError(commandError(e)),
    )
    return () => {
      live = false
    }
    // `load` is a fresh closure on every render: reload only on `key` or `reload()`
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, tick])
  const reload = useCallback(() => setTick((n) => n + 1), [])
  return { data, setData, error, reload }
}

/** Integer with thin-space thousands (1 234 567). */
export const num = (n: number | null | undefined) => (n == null ? '—' : n.toLocaleString('ru-RU'))

/** USD with enough digits for small sums. */
export function usd(n: number | null | undefined): string {
  if (n == null) return '—'
  // cents from 0,10 $ up; smaller sums keep two significant digits (0,004 $)
  if (n === 0 || n >= 0.1) return `${n.toLocaleString('ru-RU', { minimumFractionDigits: 2, maximumFractionDigits: 2 })} $`
  return `${n.toLocaleString('ru-RU', { maximumSignificantDigits: 2 })} $`
}
