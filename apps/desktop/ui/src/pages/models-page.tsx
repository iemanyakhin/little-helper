import { useEffect, useState } from 'react'
import { useData } from '@/app/data'
import { Empty, ErrorLine, num, Page, Table, Td, Th, useLoad, usd } from '@/components/lh/page'
import { Badge } from '@/components/ui/badge'
import { NativeSelect } from '@/components/ui/native-select'
import { invoke } from '@/lib/api'
import { USABLE_KEYS } from '@/lib/chat/format'
import { localDate } from '@/lib/tasks'
import { t } from '@/strings'

const PERIODS = [7, 30, 90] as const

/** Models and cost (Extended): providers with key states, tokens and cost per model and day. */
export function ModelsPage() {
  const { models, settings, reloadModels } = useData()
  const [days, setDays] = useState<number>(30)
  const { data, error } = useLoad(() => invoke('usage', { days }), days)
  useEffect(() => {
    void reloadModels()
  }, [reloadModels])

  // bars show cost when the days are priced, else tokens
  const priced = (data?.per_day ?? []).some((d) => d.cost_usd != null)
  const dayValue = (d: { cost_usd: number | null; input_tokens: number; output_tokens: number }) =>
    priced ? (d.cost_usd ?? 0) : d.input_tokens + d.output_tokens
  const max = Math.max(priced ? 0.0001 : 1, ...(data?.per_day ?? []).map(dayValue))
  const today = localDate(new Date())
  const defaultProvider = settings.default_model?.split('/')[0]
  const maxDay = data?.per_day.reduce<{ date: string; v: number } | null>((m, d) => {
    const v = dayValue(d)
    return !m || v > m.v ? { date: d.date, v } : m
  }, null)
  const chartLabel = data
    ? (priced ? t.usageCostChart : t.usageChart)(
        data.days,
        maxDay ? `${priced ? usd(maxDay.v) : num(maxDay.v)} (${maxDay.date})` : '0',
      )
    : ''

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
      <ul className="grid3 m-0 list-none p-0" aria-label={t.modelsProviders}>
        {(models?.providers ?? []).map((p) => (
          <li key={p.id} className="lh-card">
            <div className="flex items-center justify-between gap-2">
              <b className="font-semibold">{p.id}</b>
              <Badge variant={USABLE_KEYS.includes(p.key) ? 'success' : 'neutral'}>{t.keyState[p.key] ?? p.key}</Badge>
            </div>
            <div className="mt-1 truncate text-small text-fg-2">
              {[p.id === defaultProvider ? t.modelsDefault : null, p.models.join(' · ') || null].filter(Boolean).join(' · ') || '—'}
            </div>
          </li>
        ))}
      </ul>

      {error && <ErrorLine text={error} />}
      {data && (
        <>
          <div className="grid2 mt-2">
            <section className="lh-card" aria-label={t.usagePerDay}>
              <div className="flex items-baseline justify-between gap-3">
                <h2 className="t-section">{t.usageSpent(data.days, data.total.cost_usd == null ? t.noPrice : usd(data.total.cost_usd))}</h2>
              </div>
              <div
                className="bars"
                role="img"
                aria-label={chartLabel}
              >
                {data.per_day.map((d, i) => (
                  <div key={d.date} className={i === data.per_day.length - 1 && d.date === today ? 'b today' : 'b'}>
                    <i
                      style={{ height: `${(dayValue(d) / max) * 100}%` }}
                      title={`${d.date}: ${d.cost_usd != null ? usd(d.cost_usd) : num(d.input_tokens + d.output_tokens)}`}
                    />
                    <span>{Number(d.date.slice(8))}</span>
                  </div>
                ))}
              </div>
              {data.unpriced.length > 0 && (
                <p className="mt-2 mb-0 text-small text-warning-fg" role="note">
                  {t.usageUnpriced(data.unpriced.join(', '))}
                </p>
              )}
            </section>
            <dl className="lh-card m-0 grid grid-cols-2 content-start gap-x-4 gap-y-3" aria-label={t.usageTotal}>
              {[
                [t.usageTotal + ': ' + t.cost.toLowerCase(), data.total.cost_usd == null ? t.noPrice : usd(data.total.cost_usd)],
                [t.turns, num(data.total.turns)],
                [t.tokensIn, num(data.total.input_tokens)],
                [t.tokensOut, num(data.total.output_tokens)],
              ].map(([k, v]) => (
                <div key={k}>
                  <dt className="text-small text-fg-2">{k}</dt>
                  <dd className="t-title m-0 tabular" data-testid={`total-${k}`}>
                    {v}
                  </dd>
                </div>
              ))}
            </dl>
          </div>
          {!data.models.length && <Empty>{t.usageEmpty}</Empty>}
          {data.models.length > 0 && (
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
                    <Td>{m.model}</Td>
                    <Td num>{num(m.turns)}</Td>
                    <Td num>{num(m.input_tokens)}</Td>
                    <Td num>{num(m.output_tokens)}</Td>
                    <Td num>{m.cost_usd == null ? t.noPrice : usd(m.cost_usd)}</Td>
                  </tr>
                ))}
              </tbody>
            </Table>
          )}
        </>
      )}
    </Page>
  )
}
