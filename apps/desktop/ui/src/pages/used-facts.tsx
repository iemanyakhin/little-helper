import { ChevronDown, ChevronUp } from 'lucide-react'
import { useId, useState } from 'react'
import { Button } from '@/components/ui/button'
import { invoke } from '@/lib/api'
import { resolveFacts, usedFactsLabel, type ResolvedFact } from '@/lib/memory'
import { t } from '@/strings'

/**
 * «Использованы факты (N)» under an answer (memory-ui "Memory usage in chat"): collapsed;
 * expanding resolves the texts through `memory_get`, each linking to the Memory screen.
 */
export function UsedFacts({ ids, onOpen }: { ids: string[]; onOpen: (factId: string) => void }) {
  const [open, setOpen] = useState(false)
  const [facts, setFacts] = useState<Record<string, ResolvedFact>>({})
  const listId = useId()

  const toggle = async () => {
    const next = !open
    setOpen(next)
    if (!next) return
    const missing = ids.filter((id) => !facts[id])
    if (missing.length) {
      const got = await resolveFacts(missing, invoke)
      setFacts((f) => ({ ...f, ...Object.fromEntries(got.map((x) => [x.id, x])) }))
    }
  }

  return (
    <div className="contents" data-testid="used-facts">
      <button
        type="button"
        aria-expanded={open}
        aria-controls={open ? listId : undefined}
        onClick={toggle}
        className="link-btn inline-flex items-center gap-1 rounded-xs"
      >
        {usedFactsLabel(ids)}
        {open ? <ChevronUp className="size-3.5" aria-hidden /> : <ChevronDown className="size-3.5" aria-hidden />}
      </button>
      {open && (
        <ul id={listId} className="facts-pop mb-0 basis-full pl-7">
          {ids.map((id) => {
            const f = facts[id]
            return (
              <li key={id}>
                {!f ? (
                  '…'
                ) : f.missing ? (
                  <span>{t.factMissing}</span>
                ) : (
                  <>
                    <Button variant="link" className="h-auto text-left whitespace-normal" onClick={() => onOpen(id)}>
                      {f.text}
                    </Button>
                    {!f.current && <span> ({t.factPast})</span>}
                  </>
                )}
              </li>
            )
          })}
        </ul>
      )}
    </div>
  )
}
