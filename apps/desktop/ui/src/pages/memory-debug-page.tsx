import { useState } from 'react'
import { navigate } from '@/app/route'
import { Empty, ErrorLine, Page, Table, Td, Th } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Switch } from '@/components/ui/switch'
import { toast } from '@/components/ui/toast'
import { invoke, type FactHit } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { t } from '@/strings'

/** Memory debug (Extended): search as the agent does, with fused scores; reindex. */
export function MemoryDebugPage() {
  const [q, setQ] = useState('')
  const [history, setHistory] = useState(false)
  const [hits, setHits] = useState<FactHit[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const search = async () => {
    try {
      setError(null)
      setHits(await invoke('memory_search', { q, limit: 20, history }))
    } catch (e) {
      setError(commandError(e))
    }
  }
  const reindex = async () => {
    setBusy(true)
    try {
      const r = await invoke('memory_reindex')
      toast({ title: t.memDebugReindexed(r.facts) })
    } catch (e) {
      setError(commandError(e))
    } finally {
      setBusy(false)
    }
  }

  return (
    <Page
      wide
      title={t.navMemDebug}
      lead={t.memDebugLead}
      actions={
        <Button size="sm" disabled={busy} onClick={() => void reindex()}>
          {t.memDebugReindex}
        </Button>
      }
    >
      <form
        className="flex items-center gap-3"
        role="search"
        onSubmit={(e) => {
          e.preventDefault()
          void search()
        }}
      >
        <Input aria-label={t.memDebugQuery} value={q} onChange={(e) => setQ(e.target.value)} className="max-w-90" />
        <label className="flex items-center gap-2 text-small text-fg-2">
          <Switch aria-label={t.memDebugHistory} checked={history} onCheckedChange={setHistory} />
          {t.memDebugHistory}
        </label>
        <Button type="submit" variant="primary">
          {t.memDebugSearch}
        </Button>
      </form>
      {error && <ErrorLine text={error} />}
      {hits && !hits.length && <Empty>{t.memDebugNone}</Empty>}
      {hits && hits.length > 0 && (
        <Table aria-label={t.memDebugQuery}>
          <thead>
            <tr>
              <Th num>{t.memDebugRank}</Th>
              <Th num>{t.memDebugScore}</Th>
              <Th>{t.memDebugState}</Th>
              <Th>{t.memoryKind}</Th>
              <Th>{t.memoryText}</Th>
            </tr>
          </thead>
          <tbody>
            {hits.map((h, i) => (
              <tr key={h.id} data-testid="hit">
                <Td num>{i + 1}</Td>
                <Td num>{h.score.toLocaleString('ru-RU', { minimumFractionDigits: 4, maximumFractionDigits: 4 })}</Td>
                <Td>
                  <Badge variant={h.current ? 'success' : 'neutral'}>{h.current ? t.memDebugCurrent : t.memDebugPast}</Badge>
                </Td>
                <Td>{(t.kind as Record<string, string>)[h.kind] ?? h.kind}</Td>
                <Td>
                  <Button variant="link" size="sm" className="h-auto text-left whitespace-normal" onClick={() => navigate({ page: 'memory', factId: h.id })}>
                    {h.text}
                  </Button>
                </Td>
              </tr>
            ))}
          </tbody>
        </Table>
      )}
    </Page>
  )
}
