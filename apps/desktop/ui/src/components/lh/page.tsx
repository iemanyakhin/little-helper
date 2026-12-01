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
  wide?: boolean
  children: ReactNode
}) {
  return (
    <div className={cn('mx-auto px-8 pt-7 pb-12', wide ? 'max-w-[1100px]' : 'max-w-(--lh-size-content-max)')}>
      <div className="flex items-start justify-between gap-4">
        <div className="min-w-0">
          <h1 className="m-0 text-title font-semibold">{title}</h1>
          {lead && <p className="mt-1 mb-0 text-fg-2">{lead}</p>}
        </div>
        {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
      </div>
      <div className="mt-6 flex flex-col gap-6">{children}</div>
    </div>
  )
}

export function Section({ title, lead, children, ...props }: { title: string; lead?: ReactNode } & ComponentProps<'section'>) {
  return (
    <section aria-label={title} {...props}>
      <h2 className="m-0 text-body-lg font-semibold">{title}</h2>
      {lead && <p className="mt-1 mb-0 text-small text-fg-2">{lead}</p>}
      <div className="mt-2">{children}</div>
    </section>
  )
}

export function Table({ className, ...props }: ComponentProps<'table'>) {
  return (
    <div className="overflow-x-auto rounded-md border border-line bg-surface">
      <table className={cn('w-full border-collapse text-body tabular', className)} {...props} />
    </div>
  )
}

export function Th({ className, num, ...props }: ComponentProps<'th'> & { num?: boolean }) {
  return (
    <th
      scope="col"
      className={cn(
        'border-b border-line px-3 py-1.5 text-left text-small font-medium whitespace-nowrap text-fg-2',
        num && 'text-right',
        className,
      )}
      {...props}
    />
  )
}

export function Td({ className, num, ...props }: ComponentProps<'td'> & { num?: boolean }) {
  return (
    <td
      className={cn('border-b border-line px-3 py-1.5 align-top', num && 'text-right whitespace-nowrap', className)}
      {...props}
    />
  )
}

export function ErrorLine({ text }: { text: string }) {
  return (
    <p role="alert" className="m-0 py-1 text-small text-danger-fg">
      {text}
    </p>
  )
}

export function Empty({ children }: { children: ReactNode }) {
  return <p className="m-0 rounded-md border border-dashed border-line px-4 py-6 text-center text-fg-2">{children}</p>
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
  const digits = n === 0 || n >= 1 ? 2 : 4
  return `${n.toLocaleString('ru-RU', { minimumFractionDigits: digits, maximumFractionDigits: digits })} $`
}
