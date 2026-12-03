import { useState } from 'react'
import { Empty, ErrorLine, Page, Section, Table, Td, Th, useLoad } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { toast } from '@/components/ui/toast'
import { invoke, type ToolPermission } from '@/lib/api'
import { commandError, shortTime } from '@/lib/chat/format'
import { t } from '@/strings'
import { toolName } from '@/lib/tools'
import { pj } from '@/lib/workspaces'

/** The approval rule of a tool (spec: agent-loop): reads run, writes ask, some always ask. */
export function policy(p: ToolPermission): keyof typeof t.policy {
  if (p.always_ask) return 'always'
  return p.risk === 'read' ? 'auto' : 'ask'
}

/** Permissions (Extended): tools and their rule, read-only; thread-wide approvals with revoke. */
export function PermissionsPage() {
  const { data, setData, error } = useLoad(() => invoke('permissions'))
  const [revokeError, setRevokeError] = useState<string | null>(null)

  const revoke = async (threadId: string, tool: string) => {
    try {
      setRevokeError(null)
      await invoke('revoke_grant', { threadId, tool })
      setData((d) => d && { ...d, grants: d.grants.filter((g) => !(g.thread_id === threadId && g.tool === tool)) })
      toast({ title: t.permissionsRevoked(toolName(tool)) })
    } catch (e) {
      setRevokeError(commandError(e))
    }
  }

  return (
    <Page wide title={t.navPermissions} lead={t.permissionsLead}>
      {error && <ErrorLine text={error} />}
      {data && (
        <>
          <Section title={t.permissionsGrants} lead={t.permissionsGrantsLead}>
            {revokeError && <ErrorLine text={revokeError} />}
            {!data.grants.length ? (
              <Empty>{t.permissionsNoGrants}</Empty>
            ) : (
              <Table aria-label={t.permissionsGrants}>
                <thead>
                  <tr>
                    <Th>{t.permissionsTool}</Th>
                    <Th>{t.activityThread}</Th>
                    <Th>{t.time}</Th>
                    <Th>
                      <span className="sr-only">{t.permissionsRevoke}</span>
                    </Th>
                  </tr>
                </thead>
                <tbody>
                  {data.grants.map((g) => (
                    <tr key={`${g.thread_id}/${g.tool}`} data-testid="grant">
                      <Td className="font-mono">{g.tool}</Td>
                      <Td>
                        <a className="text-accent-text" href={`#/chat/${encodeURIComponent(g.thread_id)}/${g.seq}`}>
                          {g.thread_title || t.untitled}
                        </a>
                      </Td>
                      <Td className="tabular">{shortTime(g.granted_at)}</Td>
                      <Td num>
                        <Button
                          size="sm"
                          variant="danger"
                          aria-label={`${t.permissionsRevoke}: ${g.tool}, ${g.thread_title || t.untitled}`}
                          onClick={() => void revoke(g.thread_id, g.tool)}
                        >
                          {t.permissionsRevoke}
                        </Button>
                      </Td>
                    </tr>
                  ))}
                </tbody>
              </Table>
            )}
          </Section>
          <ProjectGrantsSection />
          <Section title={t.permissionsTools}>
            <Table aria-label={t.permissionsTools}>
              <thead>
                <tr>
                  <Th>{t.permissionsTool}</Th>
                  <Th>{t.permissionsRisk}</Th>
                  <Th>{t.permissionsPolicy}</Th>
                  <Th>{t.permissionsModule}</Th>
                </tr>
              </thead>
              <tbody>
                {data.tools.map((p) => {
                  const pol = policy(p)
                  return (
                    <tr key={p.name} data-testid="tool-permission">
                      <Td>
                        {toolName(p.name)}
                        <span className="ml-2 font-mono text-small text-fg-2">{p.name}</span>
                      </Td>
                      <Td>{t.risk[p.risk] ?? p.risk}</Td>
                      <Td>
                        <Badge variant={pol === 'auto' ? 'success' : pol === 'ask' ? 'info' : 'warning'}>{t.policy[pol]}</Badge>
                      </Td>
                      <Td className="text-small text-fg-2">
                        {p.module ? `${p.module}${p.part ? ` / ${p.part}` : ''}` : '—'}
                        {!p.active && ` · ${t.permissionsInactive}`}
                      </Td>
                    </tr>
                  )
                })}
              </tbody>
            </Table>
          </Section>
        </>
      )}
    </Page>
  )
}

/** Tools allowed in every conversation of a project (`allow_project`, change undoable-actions). */
function ProjectGrantsSection() {
  const { data, setData, error } = useLoad(async () => {
    const list = await invoke('workspaces_list')
    const per = await Promise.all(
      list.map(async (w) => ({ w, grants: (await invoke('project_grants', { workspaceId: w.id }).catch(() => ({ grants: [] }))).grants })),
    )
    return per.flatMap(({ w, grants }) => grants.map((g) => ({ ...g, name: w.name })))
  })
  const [problem, setProblem] = useState<string | null>(null)
  const revoke = async (workspaceId: string, tool: string) => {
    try {
      setProblem(null)
      await invoke('revoke_project_grant', { workspaceId, tool })
      setData((d) => d && d.filter((g) => !(g.workspace_id === workspaceId && g.tool === tool)))
      toast({ title: t.permissionsRevoked(toolName(tool)) })
    } catch (e) {
      setProblem(commandError(e))
    }
  }
  return (
    <Section title={t.projectGrants} lead={t.projectGrantsLead}>
      {(error || problem) && <ErrorLine text={(error || problem)!} />}
      {data && !data.length && <Empty>{t.projectNoGrants}</Empty>}
      {data && data.length > 0 && (
        <Table aria-label={t.projectGrants}>
          <thead>
            <tr>
              <Th>{t.permissionsTool}</Th>
              <Th>{pj.nav}</Th>
              <Th>{t.time}</Th>
              <Th>
                <span className="sr-only">{t.permissionsRevoke}</span>
              </Th>
            </tr>
          </thead>
          <tbody>
            {data.map((g) => (
              <tr key={`${g.workspace_id}/${g.tool}`} data-testid="project-grant">
                <Td>{toolName(g.tool)}</Td>
                <Td>
                  <a className="text-accent-text" href={`#/projects/${encodeURIComponent(g.workspace_id)}`}>
                    {g.name}
                  </a>
                </Td>
                <Td className="tabular">{shortTime(g.granted_at)}</Td>
                <Td num>
                  <Button size="sm" variant="danger" aria-label={`${t.permissionsRevoke}: ${g.tool}, ${g.name}`} onClick={() => void revoke(g.workspace_id, g.tool)}>
                    {t.permissionsRevoke}
                  </Button>
                </Td>
              </tr>
            ))}
          </tbody>
        </Table>
      )}
    </Section>
  )
}
