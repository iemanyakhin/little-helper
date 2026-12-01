import { cn } from '@/lib/utils'
import type { DiffLine } from '@/shared/types'

const SIGN = { add: '+', del: '−', ctx: ' ' } as const

export function DiffBlock({ path, lines }: { path: string; lines: DiffLine[] }) {
  return (
    <figure className="overflow-hidden rounded-md border border-border font-mono text-small" data-testid="diff">
      <figcaption className="border-b border-border bg-surface px-3 py-1 text-text-2">{path}</figcaption>
      <pre className="overflow-x-auto py-1">
        {lines.map((l, i) => (
          <div
            key={i}
            className={cn(
              'px-3 whitespace-pre',
              l.kind === 'add' && 'bg-success-bg text-success-fg',
              l.kind === 'del' && 'bg-danger-bg text-danger-fg',
            )}
          >
            <span aria-hidden className="mr-2 select-none opacity-60">
              {SIGN[l.kind]}
            </span>
            {l.kind !== 'ctx' && <span className="sr-only">{l.kind === 'add' ? 'добавлено: ' : 'удалено: '}</span>}
            {l.text || ' '}
          </div>
        ))}
      </pre>
    </figure>
  )
}
