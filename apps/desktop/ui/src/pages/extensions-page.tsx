import { useId, useState } from 'react'
import { Empty, ErrorLine, Page, Section, Table, Td, Th, useLoad, usd } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Dialog, DialogContent, DialogDescription, DialogFooter, DialogHeader, DialogTitle } from '@/components/ui/dialog'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { toast } from '@/components/ui/toast'
import { invoke } from '@/lib/api'
import { commandError, shortTime } from '@/lib/chat/format'
import { ex, type McpServerConfig, type McpServerInfo, type McpToolInfo, type RoutingPolicy } from '@/lib/extensions'

/** «Расширения» (Extended): skills, MCP servers, routing and budget (spec: desktop-extensions). */
export function ExtensionsPage() {
  return (
    <Page wide title={ex.title} lead={ex.lead}>
      <SkillsSection />
      <McpSection />
      <RoutingSection />
    </Page>
  )
}

/** Ask before a destructive action. */
function Confirm({ text, onYes, onClose }: { text: string | null; onYes: () => void; onClose: () => void }) {
  return (
    <Dialog open={text !== null} onOpenChange={(o) => !o && onClose()}>
      <DialogContent>
        <DialogHeader>
          <DialogTitle>{ex.remove}</DialogTitle>
          <DialogDescription>{text}</DialogDescription>
        </DialogHeader>
        <DialogFooter>
          <Button onClick={onClose}>Отмена</Button>
          <Button
            variant="danger"
            onClick={() => {
              onYes()
              onClose()
            }}
          >
            {ex.remove}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  )
}

function SkillsSection() {
  const { data, error, reload } = useLoad(() => invoke('skills_list'))
  const [source, setSource] = useState('')
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const [removing, setRemoving] = useState<string | null>(null)
  const fieldId = useId()

  const importFrom = async (src: string) => {
    if (!src.trim()) return
    setBusy(true)
    setProblem(null)
    try {
      const r = await invoke('skills_import', { request: { source: src.trim() } })
      toast({ title: ex.imported(r.installed.length) })
      if (r.skipped.length) setProblem(r.skipped.map((s) => ex.skipped(s.name ?? s.path, s.reason)).join('\n'))
      setSource('')
      reload()
    } catch (e) {
      setProblem(commandError(e))
    } finally {
      setBusy(false)
    }
  }

  const remove = async (name: string) => {
    try {
      await invoke('skill_remove', { name })
      toast({ title: ex.removed(name) })
      reload()
    } catch (e) {
      setProblem(commandError(e))
    }
  }

  return (
    <Section first title={ex.skills} lead={ex.skillsLead}>
      {error && <ErrorLine text={error} />}
      {data && (
        <>
          {!data.skills.length ? (
            <Empty>{ex.noSkills}</Empty>
          ) : (
            <ul className="m-0 flex list-none flex-col gap-2 p-0" aria-label={ex.skills}>
              {data.skills.map((s) => (
                <li key={s.name} data-testid="skill" className="lh-card flex items-start gap-3 px-4 py-3">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span className="font-mono text-body">{s.name}</span>
                      {s.scope === 'project' && <Badge variant="info">{ex.project}</Badge>}
                      {s.has_scripts && <Badge variant="warning">{ex.scripts}</Badge>}
                      {s.origin && <Badge variant="outline">{s.origin.kind}</Badge>}
                    </div>
                    <p className="m-0 mt-1 text-small text-fg-2">{s.description}</p>
                  </div>
                  {s.scope === 'user' && (
                    <Button size="sm" variant="danger" aria-label={`${ex.remove}: ${s.name}`} onClick={() => setRemoving(s.name)}>
                      {ex.remove}
                    </Button>
                  )}
                </li>
              ))}
            </ul>
          )}
          <div className="mt-3 flex flex-wrap items-center gap-2">
            <span className="text-small text-fg-2">{ex.importFrom}</span>
            {data.sources
              .filter((s) => s.available)
              .map((s) => (
                <Button key={s.id} size="sm" disabled={busy} onClick={() => void importFrom(s.id)}>
                  {s.label}
                  {s.skills != null ? ` (${s.skills})` : ''}
                </Button>
              ))}
          </div>
          <form
            className="mt-2 flex flex-wrap items-end gap-2"
            onSubmit={(e) => {
              e.preventDefault()
              void importFrom(source)
            }}
          >
            <label htmlFor={fieldId} className="sr-only">
              {ex.sourceField}
            </label>
            <Input
              id={fieldId}
              className="max-w-md flex-1"
              placeholder={ex.sourcePlaceholder}
              value={source}
              onChange={(e) => setSource(e.target.value)}
            />
            <Button type="submit" variant="primary" disabled={busy || !source.trim()}>
              {busy ? ex.importing : ex.importBtn}
            </Button>
          </form>
          {problem && <p className="m-0 mt-2 whitespace-pre-line text-small text-danger-fg">{problem}</p>}
        </>
      )}
      <Confirm text={removing && ex.removeConfirm(removing)} onYes={() => removing && void remove(removing)} onClose={() => setRemoving(null)} />
    </Section>
  )
}

function stateVariant(s: McpServerInfo['state']) {
  return s === 'connected' ? 'success' : s === 'error' ? 'danger' : 'neutral'
}

function McpSection() {
  const { data, error, reload } = useLoad(() => invoke('mcp_servers'))
  const [open, setOpen] = useState<string | null>(null)
  const [tools, setTools] = useState<McpToolInfo[] | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const [removing, setRemoving] = useState<string | null>(null)
  const [name, setName] = useState('')
  const [target, setTarget] = useState('')
  const nameId = useId()
  const targetId = useId()

  const showTools = async (n: string) => {
    if (open === n) {
      setOpen(null)
      return
    }
    setProblem(null)
    try {
      const r = await invoke('mcp_server_tools', { name: n })
      setTools(r.tools)
      setOpen(n)
    } catch (e) {
      setProblem(commandError(e))
    }
  }

  const add = async () => {
    const t = target.trim()
    const config: McpServerConfig = /^https?:\/\//.test(t)
      ? { transport: 'http', url: t }
      : { transport: 'stdio', command: t.split(/\s+/)[0], args: t.split(/\s+/).slice(1) }
    setProblem(null)
    try {
      const s = await invoke('mcp_server_add', { request: { name: name.trim(), config } })
      toast({ title: ex.mcpAdded(s.name) })
      setName('')
      setTarget('')
      reload()
    } catch (e) {
      setProblem(commandError(e))
    }
  }

  const remove = async (n: string) => {
    try {
      await invoke('mcp_server_remove', { name: n })
      toast({ title: ex.removed(n) })
      reload()
    } catch (e) {
      setProblem(commandError(e))
    }
  }

  return (
    <Section title={ex.mcp} lead={ex.mcpLead}>
      {error && <ErrorLine text={error} />}
      {data && !data.servers.length && <Empty>{ex.noMcp}</Empty>}
      {data && data.servers.length > 0 && (
        <ul className="m-0 flex list-none flex-col gap-2 p-0" aria-label={ex.mcp}>
          {data.servers.map((s) => (
            <li key={`${s.scope}/${s.name}`} data-testid="mcp-server" className="lh-card px-4 py-3">
              <div className="flex flex-wrap items-center gap-2">
                <span className="font-mono text-body">{s.name}</span>
                <Badge variant="outline">{s.transport}</Badge>
                <Badge variant={stateVariant(s.state)}>{ex.state[s.state] ?? s.state}</Badge>
                {s.state === 'connected' && <span className="text-small text-fg-2">{ex.toolsCount(s.tools)}</span>}
                <span className="flex-1" />
                {s.state === 'connected' && (
                  <Button size="sm" aria-expanded={open === s.name} onClick={() => void showTools(s.name)}>
                    {open === s.name ? ex.hideTools : ex.showTools}
                  </Button>
                )}
                {s.scope === 'user' && (
                  <Button size="sm" variant="danger" aria-label={`${ex.remove}: ${s.name}`} onClick={() => setRemoving(s.name)}>
                    {ex.remove}
                  </Button>
                )}
              </div>
              <p className="m-0 mt-1 truncate font-mono text-small text-fg-2">{s.target}</p>
              {s.error && <p className="m-0 mt-1 text-small text-danger-fg">{s.error}</p>}
              {s.missing_secrets?.map((a) => (
                <p key={a} className="m-0 mt-1 text-small text-warning-fg">
                  {ex.missingSecret(a)}
                </p>
              ))}
              {open === s.name && tools && (
                <Table aria-label={`${ex.showTools}: ${s.name}`} className="mt-2">
                  <thead>
                    <tr>
                      <Th>{ex.mcpName}</Th>
                      <Th>Риск</Th>
                      <Th>Описание</Th>
                    </tr>
                  </thead>
                  <tbody>
                    {tools.map((t) => (
                      <tr key={t.name} data-testid="mcp-tool">
                        <Td className="font-mono">{t.name}</Td>
                        <Td>{t.hidden ? ex.hidden : ex.risk[t.risk]}</Td>
                        <Td className="text-fg-2">{t.description}</Td>
                      </tr>
                    ))}
                  </tbody>
                </Table>
              )}
            </li>
          ))}
        </ul>
      )}
      <form
        className="mt-3 flex flex-wrap items-end gap-2"
        onSubmit={(e) => {
          e.preventDefault()
          void add()
        }}
      >
        <div className="flex flex-col gap-1">
          <label htmlFor={nameId} className="text-small text-fg-2">
            {ex.mcpName}
          </label>
          <Input id={nameId} className="w-40" value={name} onChange={(e) => setName(e.target.value)} />
        </div>
        <div className="flex min-w-64 flex-1 flex-col gap-1">
          <label htmlFor={targetId} className="text-small text-fg-2">
            {ex.mcpTarget}
          </label>
          <Input id={targetId} value={target} placeholder={ex.mcpTargetHint} onChange={(e) => setTarget(e.target.value)} />
        </div>
        <Button type="submit" variant="primary" disabled={!name.trim() || !target.trim()}>
          {ex.addMcp}
        </Button>
      </form>
      {problem && <ErrorLine text={problem} />}
      <Confirm text={removing && ex.mcpRemoveConfirm(removing)} onYes={() => removing && void remove(removing)} onClose={() => setRemoving(null)} />
    </Section>
  )
}

function RoutingSection() {
  const { data, setData, error } = useLoad(() => invoke('routing_view'))
  const [daily, setDaily] = useState<string | null>(null)
  const [monthly, setMonthly] = useState<string | null>(null)
  const [mode, setMode] = useState<string | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const dailyId = useId()
  const monthlyId = useId()
  const modeId = useId()

  if (error) return <Section title={ex.routing}>{<ErrorLine text={error} />}</Section>
  if (!data) return <Section title={ex.routing}>{null}</Section>
  const b = data.policy.budget ?? {}
  const dailyV = daily ?? (b.daily_usd != null ? String(b.daily_usd) : '')
  const monthlyV = monthly ?? (b.monthly_usd != null ? String(b.monthly_usd) : '')
  const modeV = mode ?? b.on_exceeded ?? 'downgrade'
  const parse = (v: string) => (v.trim() === '' ? undefined : Number(v.replace(',', '.')))

  const save = async () => {
    setProblem(null)
    const policy: RoutingPolicy = {
      ...data.policy,
      budget: { daily_usd: parse(dailyV), monthly_usd: parse(monthlyV), on_exceeded: modeV as 'downgrade' | 'block' },
    }
    try {
      const v = await invoke('routing_save', { policy })
      setData(v)
      setDaily(null)
      setMonthly(null)
      setMode(null)
      toast({ title: ex.saved })
    } catch (e) {
      setProblem(commandError(e))
    }
  }

  const s = data.spend
  const limit = (l?: number) => (l != null ? ` ${ex.of} ${usd(l)}` : '')
  return (
    <Section title={ex.routing} lead={ex.routingLead}>
      {!data.configured && <p className="m-0 text-small text-fg-2">{ex.noPolicy}</p>}
      <div className="flex flex-wrap gap-6" data-testid="spend">
        <div>
          <div className="text-small text-fg-2">{ex.spendToday}</div>
          <div className="tabular text-body">
            {usd(s.today_usd)}
            {limit(s.daily_limit_usd)}
          </div>
        </div>
        <div>
          <div className="text-small text-fg-2">{ex.spendMonth}</div>
          <div className="tabular text-body">
            {usd(s.month_usd)}
            {limit(s.monthly_limit_usd)}
          </div>
        </div>
        {s.exceeded && (
          <Badge variant="warning" className="self-center">
            {ex.exceeded}
          </Badge>
        )}
      </div>
      <form
        className="mt-3 flex flex-wrap items-end gap-3"
        onSubmit={(e) => {
          e.preventDefault()
          void save()
        }}
      >
        <div className="flex flex-col gap-1">
          <label htmlFor={dailyId} className="text-small text-fg-2">
            {ex.daily}
          </label>
          <Input id={dailyId} inputMode="decimal" className="w-28" value={dailyV} onChange={(e) => setDaily(e.target.value)} />
        </div>
        <div className="flex flex-col gap-1">
          <label htmlFor={monthlyId} className="text-small text-fg-2">
            {ex.monthly}
          </label>
          <Input id={monthlyId} inputMode="decimal" className="w-28" value={monthlyV} onChange={(e) => setMonthly(e.target.value)} />
        </div>
        <div className="flex flex-col gap-1">
          <label htmlFor={modeId} className="text-small text-fg-2">
            {ex.onExceeded}
          </label>
          <NativeSelect id={modeId} value={modeV} onChange={(e) => setMode(e.target.value)}>
            <option value="downgrade">{ex.downgrade}</option>
            <option value="block">{ex.block}</option>
          </NativeSelect>
        </div>
        <Button type="submit" variant="primary">
          {ex.save}
        </Button>
      </form>
      {problem && <ErrorLine text={problem} />}
      <h3 className="t-section mt-4">{ex.classes}</h3>
      <Table aria-label={ex.classes}>
        <thead>
          <tr>
            <Th>Задача</Th>
            <Th>Класс</Th>
            <Th>Модели</Th>
          </tr>
        </thead>
        <tbody>
          {Object.entries(data.task_classes).map(([task, cls]) => (
            <tr key={task}>
              <Td className="font-mono">{task}</Td>
              <Td>{cls}</Td>
              <Td className="font-mono text-fg-2">{(data.policy.classes?.[cls] ?? []).join(', ') || '—'}</Td>
            </tr>
          ))}
        </tbody>
      </Table>
      <h3 className="t-section mt-4">{ex.keyTerms}</h3>
      <ul className="m-0 list-none p-0 text-small">
        {Object.entries(data.key_terms).map(([k, v]) => (
          <li key={k}>
            <span className="font-mono">{k}</span>: {ex.term[v] ?? v}
          </li>
        ))}
      </ul>
      <h3 className="t-section mt-4">{ex.recent}</h3>
      {!data.recent.length ? (
        <p className="m-0 text-small text-fg-2">{ex.noRecent}</p>
      ) : (
        <ul className="m-0 flex list-none flex-col gap-1 p-0" aria-label={ex.recent}>
          {data.recent.slice(0, 10).map((d, i) => (
            <li key={`${d.at}-${i}`} data-testid="route-decision" className="text-small">
              <span className="tabular text-fg-2">{d.at ? shortTime(d.at) : ''}</span> {d.task} · {d.origin} →{' '}
              <span className="font-mono">{d.model ?? '—'}</span>
              {d.notice && <span className={d.model ? 'text-warning-fg' : 'text-danger-fg'}> — {d.notice}</span>}
            </li>
          ))}
        </ul>
      )}
    </Section>
  )
}
