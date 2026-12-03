import { Pin } from 'lucide-react'
import { useCallback, useEffect, useState } from 'react'
import { useData } from '@/app/data'
import { useMode } from '@/app/mode'
import { navigate } from '@/app/route'
import { Button } from '@/components/ui/button'
import { ErrorLine, Table, Td, Th } from '@/components/lh/page'
import { invoke, type Thread } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { ch, isLocalModel, isTelegram, modelName, whenShort } from '@/lib/chat/threads'
import { RenameInput, ThreadMenu, useThreadActions, useWorkspaces } from './chat-threads'

/**
 * A project's «Разговоры» (change add-chat-organization; prototype v2 project.html): title,
 * last message time, model, the «…» menu; «Новый чат» starts a conversation in the project.
 */
export function ProjectThreads({ workspaceId, name }: { workspaceId: string; name: string }) {
  const data = useData()
  const [mode] = useMode()
  const workspaces = useWorkspaces()
  const [list, setList] = useState<{ id: string; threads: Thread[] } | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [renaming, setRenaming] = useState<string | null>(null)
  const [version, setVersion] = useState(0)
  const actions = useThreadActions(useCallback(() => setVersion((n) => n + 1), []))

  useEffect(() => {
    let live = true
    invoke('threads_query', { query: { project: workspaceId } })
      .then((l) => {
        if (!live) return
        setList({ id: workspaceId, threads: l })
        setError(null)
      })
      .catch((e) => live && setError(commandError(e)))
    return () => {
      live = false
    }
  }, [workspaceId, data.threads, version])

  const threads = list?.id === workspaceId ? list.threads : null
  if (error) return <ErrorLine text={error} />
  if (!threads) return <p className="text-fg-2">…</p>
  if (!threads.length)
    return (
      <div className="lh-card px-4 py-8 text-center">
        <h3 className="m-0 font-semibold">{ch.projectEmpty}</h3>
        <p className="mt-1 mb-3 text-fg-2">{ch.projectEmptyLead(name)}</p>
        <Button variant="primary" onClick={() => navigate({ page: 'chat', newIn: workspaceId })}>
          {ch.newChat}
        </Button>
      </div>
    )
  return (
    <Table aria-label={ch.tabChats}>
      <thead>
        <tr>
          <Th>{ch.colThread}</Th>
          <Th>{ch.colLast}</Th>
          <Th>{ch.colModel}</Th>
          <Th num>
            <span className="sr-only">{ch.colActions}</span>
          </Th>
        </tr>
      </thead>
      <tbody>
        {threads.map((t) => {
          const model = t.last_model || t.model || data.settings.default_model
          return (
            <tr key={t.id}>
              <Td className="wrap">
                {renaming === t.id ? (
                  <RenameInput
                    value={t.title ?? ''}
                    onDone={(title) => {
                      setRenaming(null)
                      if (title !== null) void actions.rename(t, title)
                    }}
                  />
                ) : (
                  <a className="font-medium text-fg no-underline hover:underline" href={`#/chat/${encodeURIComponent(t.id)}`}>
                    {t.pinned && (
                      <>
                        <Pin aria-hidden className="mr-1 inline size-3 align-[-1px]" strokeWidth={1.5} />
                        <span className="sr-only">{ch.pinnedMark}</span>
                      </>
                    )}
                    {t.title || '—'}
                    {isTelegram(t) && <span className="tg-badge ml-1.5">{ch.telegram}</span>}
                  </a>
                )}
              </Td>
              <Td className="tabular">{whenShort(t.updated_at)}</Td>
              <Td>
                <span className="inline-flex items-center gap-1.5">
                  <span className={isLocalModel(model) ? 'dot local' : 'dot cloud'} aria-hidden />
                  {mode === 'extended' ? <span className="font-mono text-small">{model ?? '—'}</span> : modelName(model)}
                </span>
              </Td>
              <Td num>
                <ThreadMenu thread={t} workspaces={workspaces} actions={actions} current={null} onRename={() => setRenaming(t.id)} />
              </Td>
            </tr>
          )
        })}
      </tbody>
    </Table>
  )
}
