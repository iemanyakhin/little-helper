import { useEffect, useState } from 'react'
import { useData } from '@/app/data'
import { Empty, ErrorLine, num, Page, Section, Table, Td, Th, useLoad, usd } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { NativeSelect } from '@/components/ui/native-select'
import { invoke } from '@/lib/api'
import { USABLE_KEYS } from '@/lib/chat/format'
import { t } from '@/strings'

const PERIODS = [7, 30, 90] as const

/** Models and cost (Extended): providers with key states, tokens and cost per model and day. */
export function ModelsPage() {
  const { models, reloadModels } = useData()
  const [days, setDays] = useState<number>(30)
  const { data, error } = useLoad(() => invoke('usage', { days }), days)
  useEffect(() => {
    void reloadModels()
  }, [reloadModels])

  const max = Math.max(1, ...(data?.per_day ?? []).map((d) => d.input_tokens + d.output_tokens))
  const maxDay = data?.per_day.reduce<{ date: string; v: number } | null>((m, d) => {
    const v = d.input_tokens + d.output_tokens
    return !m || v > m.v ? { date: d.date, v } : m
  }, null)

  return (
    <Page
      wide
      title={t.navModels}
      lead={t.modelsLead}
      actions={
        <label className="flex items-center gap-2 text-small text-fg-2">
          {t.usagePeriod}
          <NativeSelect aria-label={t.usagePeriod} value={days} onChange={(e) => setDays(Number(e.target.value))}>
            {PERIODS.map((p) => (
              <option key={p} value={p}>
                {t.usageDays(p)}
              </option>
            ))}
          </NativeSelect>
        </label>
      }
    >
      <Section title={t.modelsProviders}>
        <ul className="m-0 grid list-none grid-cols-3 gap-3 p-0" aria-label={t.modelsProviders}>
          {(models?.providers ?? []).map((p) => (
            <li key={p.id} className="rounded-md border border-line bg-surface p-3">
              <div className="flex items-center justify-between gap-2">
                <b className="font-semibold">{p.id}</b>
                <Badge variant={USABLE_KEYS.includes(p.key) ? 'success' : 'warning'}>{t.keyState[p.key] ?? p.key}</Badge>
              </div>
              <div className="mt-1 truncate font-mono text-small text-fg-2">{p.models.join(', ') || '—'}</div>
            </li>
          ))}
        </ul>
      </Section>

      {error && <ErrorLine text={error} />}
      {data && (
        <>
          <dl className="m-0 grid grid-cols-4 gap-3" aria-label={t.usageTotal}>
            {[
              [t.usageTotal + ': ' + t.cost.toLowerCase(), data.total.cost_usd == null ? t.noPrice : usd(data.total.cost_usd)],
              [t.turns, num(data.total.turns)],
              [t.tokensIn, num(data.total.input_tokens)],
              [t.tokensOut, num(data.total.output_tokens)],
            ].map(([k, v]) => (
              <div key={k} className="rounded-md border border-line bg-surface p-3">
                <dt className="text-small text-fg-2">{k}</dt>
                <dd className="m-0 text-title font-semibold tabular" data-testid={`total-${k}`}>
                  {v}
                </dd>
              </div>
            ))}
          </dl>
          {data.unpriced.length > 0 && (
            <p className="m-0 text-small text-warning-fg" role="note">
              {t.usageUnpriced(data.unpriced.join(', '))}
            </p>
          )}
          {!data.models.length && <Empty>{t.usageEmpty}</Empty>}
          {data.models.length > 0 && (
            <>
              <Section title={t.usagePerModel}>
                <Table aria-label={t.usagePerModel}>
                  <thead>
                    <tr>
                      <Th>{t.model}</Th>
                      <Th num>{t.turns}</Th>
                      <Th num>{t.tokensIn}</Th>
                      <Th num>{t.tokensOut}</Th>
                      <Th num>{t.cost}</Th>
                    </tr>
                  </thead>
                  <tbody>
                    {data.models.map((m) => (
                      <tr key={m.model}>
                        <Td className="font-mono text-small">{m.model}</Td>
                        <Td num>{num(m.turns)}</Td>
                        <Td num>{num(m.input_tokens)}</Td>
                        <Td num>{num(m.output_tokens)}</Td>
                        <Td num>{m.cost_usd == null ? t.noPrice : usd(m.cost_usd)}</Td>
                      </tr>
                    ))}
                  </tbody>
                </Table>
              </Section>
              <Section title={t.usagePerDay}>
                <div
                  role="img"
                  aria-label={t.usageChart(data.days, maxDay ? `${num(maxDay.v)} (${maxDay.date})` : '0')}
                  className="flex h-32 items-end gap-1 rounded-md border border-line bg-surface p-3"
                >
                  {data.per_day.map((d) => (
                    <div key={d.date} className="flex h-full max-w-10 min-w-3 flex-1 flex-col items-center justify-end gap-1">
                      <div
                        className="w-full rounded-xs bg-accent"
                        style={{ height: `${((d.input_tokens + d.output_tokens) / max) * 100}%` }}
                        title={`${d.date}: ${num(d.input_tokens + d.output_tokens)}`}
                      />
                      <span className="text-caption text-fg-2 tabular">{d.date.slice(8)}</span>
                    </div>
                  ))}
                </div>
              </Section>
            </>
          )}
        </>
      )}
    </Page>
  )
}
