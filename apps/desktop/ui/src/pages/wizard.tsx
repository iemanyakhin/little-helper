import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Switch } from '@/components/ui/switch'
import { ErrorDetails } from '@/components/lh/error-notice'
import { Icon } from '@/components/lh/icons'
import { KeychainMock, StepsList, UpdateServiceButton } from '@/components/lh/service-update'
import { Extended } from '@/app/mode'
import { invoke, type DaemonStatus, type ModelList, type ModuleInfo } from '@/lib/api'
import { defaultModelChoice } from '@/lib/chat/format'
import { describeError, type HumanError } from '@/lib/errors'
import { KEY_PROVIDERS, setOnboardingDone, waitSignIn, type ChatgptStatus } from '@/lib/onboarding'
import { ob } from '@/strings-onboarding'

// First-run wizard (change add-onboarding-wizard; prototype v2 wizard.html): service with the
// Keychain explanation before the system dialog, who answers (ChatGPT sign-in / API key / this
// Mac), the default model, modules and the calendar, three first requests. Every step reads the
// current state first, so running it again changes nothing that is already set up.

type Auth = 'chatgpt' | 'key' | 'local'

const PRODUCTIVITY = 'productivity'
const GOALS_PART = 'goals'
/** The local provider preset (lh-models). */
const LOCAL = 'ollama'

function Choice({
  pressed,
  onClick,
  icon,
  title,
  hint,
  badge,
}: {
  pressed: boolean
  onClick: () => void
  icon: ReactNode
  title: string
  hint: string
  badge?: ReactNode
}) {
  return (
    <button type="button" className="choice" aria-pressed={pressed} onClick={onClick}>
      <span className="ic" aria-hidden>
        {icon}
      </span>
      <span>
        <b>{title}</b>
        <span className="d">{hint}</span>
      </span>
      {badge ?? <span />}
    </button>
  )
}

const Tag = ({ local }: { local?: boolean }) => (
  <span className={`rounded-full px-2 text-caption ${local ? 'bg-success-bg text-success-fg' : 'bg-info-bg text-info-fg'}`}>
    {local ? ob.onMac : ob.cloud}
  </span>
)

function Failure({ error }: { error: HumanError | null }) {
  if (!error) return null
  return (
    <div className="mt-3 flex flex-col gap-1" role="alert" data-testid="wizard-error">
      <p className="m-0">
        <b>{error.title}</b> {error.hint}
      </p>
      <ErrorDetails raw={error.raw} />
    </div>
  )
}

const Ok = ({ children }: { children: ReactNode }) => (
  <p className="ok-line m-0" role="status">
    <span aria-hidden>✓</span> {children}
  </p>
)

/**
 * The wizard over the whole window. `status` is the last health answer (the app may not have a
 * running service yet); `onStatus` reports a new one; `onDone` closes the wizard (finished or
 * skipped) with an optional first request to send.
 */
export function Wizard({
  status,
  onStatus,
  onDone,
}: {
  status: DaemonStatus | null
  onStatus: (s: DaemonStatus) => void
  onDone: (firstRequest?: string) => void
}) {
  const [step, setStep] = useState(0)
  const [reached, setReached] = useState(0)
  const go = (i: number) => {
    setStep(i)
    setReached((r) => Math.max(r, i))
  }
  const running = Boolean(status?.running)

  // ---- shared state, read again whenever a step opens ----
  const [models, setModels] = useState<ModelList | null>(null)
  const [defaultModel, setDefaultModel] = useState<string | null>(null)
  const [chatgpt, setChatgpt] = useState<ChatgptStatus | null>(null)
  const [modules, setModules] = useState<ModuleInfo[] | null>(null)
  const [calendar, setCalendar] = useState<boolean | null>(null)
  const reload = useCallback(async () => {
    const [m, s, c, l, cal] = await Promise.allSettled([
      invoke('list_models'),
      invoke('get_settings'),
      invoke('chatgpt_status'),
      invoke('list_modules'),
      invoke('calendar_today'),
    ])
    if (m.status === 'fulfilled') setModels(m.value)
    if (s.status === 'fulfilled') setDefaultModel(s.value.default_model)
    setChatgpt(c.status === 'fulfilled' ? c.value : null)
    if (l.status === 'fulfilled') setModules(l.value.modules)
    setCalendar(cal.status === 'fulfilled' ? cal.value.connected : null)
  }, [])
  useEffect(() => {
    if (running) void Promise.resolve().then(reload)
  }, [running, step, reload])

  const finish = (q?: string) => {
    setOnboardingDone(true)
    onDone(q)
  }

  const mainRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    mainRef.current?.querySelector('h2')?.focus()
  }, [step])

  const foot = (canNext: boolean) => (
    <div className="wiz-foot">
      {step > 0 && (
        <Button variant="ghost" onClick={() => go(step - 1)}>
          {ob.back}
        </Button>
      )}
      <span className="push" />
      {step < ob.steps.length - 1 && (
        <Button variant="ghost" onClick={() => go(step + 1)}>
          {ob.skip}
        </Button>
      )}
      <Button variant="primary" onClick={() => go(step + 1)} disabled={!canNext}>
        {ob.next}
      </Button>
    </div>
  )

  let body: ReactNode
  if (step === 0) body = <ServiceStep status={status} onStatus={onStatus} foot={foot} />
  else if (step === 1)
    body = <AuthStep running={running} models={models} chatgpt={chatgpt} reload={reload} foot={foot} />
  else if (step === 2) body = <ModelStep models={models} value={defaultModel} onChange={setDefaultModel} foot={foot} />
  else if (step === 3)
    body = <ModulesStep modules={modules} setModules={setModules} calendar={calendar} setCalendar={setCalendar} foot={foot} />
  else
    body = (
      <TryStep
        running={running}
        answers={defaultModel}
        calendar={Boolean(calendar)}
        back={() => go(step - 1)}
        finish={finish}
      />
    )

  return (
    <div className="wiz" data-testid="wizard">
      <aside className="wiz-side" aria-label={ob.title}>
        <div className="brand">
          <span className="logo" aria-hidden>
            <Icon name="quick" size={16} />
          </span>
          Little Helper
        </div>
        <ol className="m-0 flex list-none flex-col gap-1 p-0">
          {ob.steps.map((n, i) => (
            <li key={n}>
              <button
                type="button"
                className={`wstep ${i < step ? 'done' : ''}`}
                aria-current={i === step ? 'step' : undefined}
                disabled={i > reached}
                onClick={() => go(i)}
              >
                <span className="n" aria-hidden>
                  {i < step ? '✓' : i + 1}
                </span>
                {n}
              </button>
            </li>
          ))}
        </ol>
        <div className="grow" />
        <p className="m-0 text-small text-fg-2">{ob.rerunHint}</p>
        <Button variant="ghost" size="sm" onClick={() => finish()}>
          {ob.skipAll}
        </Button>
      </aside>
      <main className="wiz-main" ref={mainRef}>
        <div className="wiz-in">
          <div className="mb-2 text-small text-fg-2">{ob.stepOf(step + 1, ob.steps.length)}</div>
          {body}
        </div>
      </main>
    </div>
  )
}

type Foot = (canNext: boolean) => ReactNode

function ServiceStep({ status, onStatus, foot }: { status: DaemonStatus | null; onStatus: (s: DaemonStatus) => void; foot: Foot }) {
  const [phase, setPhase] = useState<number | null>(null)
  const [error, setError] = useState<HumanError | null>(null)
  const install = async () => {
    setError(null)
    setPhase(0)
    // install_service is one call: copy, start and the health check run inside it
    const t1 = setTimeout(() => setPhase((p) => (p === 0 ? 1 : p)), 600)
    const t2 = setTimeout(() => setPhase((p) => (p === 1 ? 2 : p)), 1500)
    try {
      const s = await invoke('install_service')
      setPhase(3)
      onStatus(s)
    } catch (e) {
      setPhase(null)
      setError(describeError(e))
    } finally {
      clearTimeout(t1)
      clearTimeout(t2)
    }
  }
  const running = Boolean(status?.running)
  return (
    <>
      <h2 tabIndex={-1}>{ob.svcTitle}</h2>
      <p className="lead">{ob.svcLead}</p>
      {running && !status?.outdated && phase === null && <Ok>{ob.svcAlready}</Ok>}
      {running && status?.outdated && (
        <div className="callout flex flex-wrap items-center gap-3">
          <span className="flex-1">{ob.svcOutdated}</span>
          <UpdateServiceButton onUpdated={onStatus} />
        </div>
      )}
      {(!running || phase !== null) && (
        <>
          <div className="callout">
            <b>{ob.keychainCallout}</b> {ob.keychainCalloutText}
          </div>
          <KeychainMock />
          {phase !== null && <StepsList labels={ob.svcSteps} current={phase} testId="install-steps" />}
          {phase === 3 && status?.version && (
            <div className="mt-3">
              <Ok>{ob.svcRunning(status.version)}</Ok>
            </div>
          )}
        </>
      )}
      <Failure error={error} />
      <Extended>
        <p className="mt-3 mb-0 font-mono text-small text-fg-2">= lh service install</p>
      </Extended>
      {running ? (
        foot(true)
      ) : (
        <div className="wiz-foot">
          <span className="push" />
          <Button variant="primary" onClick={() => void install()} disabled={phase !== null}>
            {phase !== null ? ob.svcInstalling : ob.svcInstall}
          </Button>
        </div>
      )}
    </>
  )
}

function AuthStep({
  running,
  models,
  chatgpt,
  reload,
  foot,
}: {
  running: boolean
  models: ModelList | null
  chatgpt: ChatgptStatus | null
  reload: () => Promise<void>
  foot: Foot
}) {
  const provider = (id: string) => models?.providers.find((p) => p.id === id)
  const keyed = KEY_PROVIDERS.filter((p) => provider(p.id)?.key === 'ok')
  const signedIn = Boolean(chatgpt?.signed_in)
  const [auth, setAuth] = useState<Auth>(signedIn || !keyed.length ? 'chatgpt' : 'key')
  const [signing, setSigning] = useState<ChatgptStatus | null>(null)
  const [error, setError] = useState<HumanError | null>(null)
  const [keyProvider, setKeyProvider] = useState(KEY_PROVIDERS[0].id)
  const [key, setKey] = useState('')
  const [saved, setSaved] = useState<string | null>(null)
  const alive = useRef(true)
  useEffect(
    () => () => {
      alive.current = false
    },
    [],
  )

  const signIn = async () => {
    setError(null)
    try {
      const s = await invoke('chatgpt_login')
      setSigning(s)
      const end = s.login === 'waiting' ? await waitSignIn(() => !alive.current) : s
      if (!alive.current || !end) return
      setSigning(null)
      if (end.login === 'failed') setError(describeError({ code: 'auth', message: end.error ?? 'sign-in failed' }))
      await reload()
    } catch (e) {
      setSigning(null)
      setError(describeError(e))
    }
  }

  const saveKey = async () => {
    if (!key.trim()) return
    setError(null)
    try {
      await invoke('secret_set', { account: keyProvider, value: key })
      setKey('')
      setSaved(keyProvider)
      await reload()
    } catch (e) {
      setError(describeError(e))
    }
  }

  const who = chatgpt?.accounts.find((a) => a.active)
  const local = provider(LOCAL)
  const ready = signedIn || keyed.length > 0 || Boolean(saved) || (auth === 'local' && Boolean(local?.models.length))
  const keyName = (id: string) => KEY_PROVIDERS.find((p) => p.id === id)?.name ?? id

  return (
    <>
      <h2 tabIndex={-1}>{ob.authTitle}</h2>
      <p className="lead">{ob.authLead}</p>
      <div role="group" aria-label={ob.authTitle}>
        <Choice pressed={auth === 'chatgpt'} onClick={() => setAuth('chatgpt')} icon={<Icon name="chat" size={16} />} title={ob.authChatgpt} hint={ob.authChatgptHint} badge={<Tag />} />
        <Choice pressed={auth === 'key'} onClick={() => setAuth('key')} icon={<Icon name="lock" size={16} />} title={ob.authKey} hint={ob.authKeyHint} badge={<Tag />} />
        <Choice pressed={auth === 'local'} onClick={() => setAuth('local')} icon={<Icon name="models" size={16} />} title={ob.authLocal} hint={ob.authLocalHint} badge={<Tag local />} />
      </div>
      <div className="mt-3">
        {auth === 'chatgpt' &&
          (signedIn ? (
            <Ok>{ob.signedIn(who?.email ?? who?.label ?? 'ChatGPT')}</Ok>
          ) : signing ? (
            <div className="flex flex-col gap-2">
              <p className="m-0 text-fg-2" role="status">
                <span className="dot ok" aria-hidden /> {ob.signingIn}
              </p>
              {signing.url && (
                <div className="code-box">
                  <span title={signing.url}>
                    {ob.signInManual}: {signing.url}
                  </span>
                </div>
              )}
            </div>
          ) : (
            <div className="flex items-center gap-3">
              <Button variant="primary" onClick={() => void signIn()} disabled={!running}>
                {error ? ob.signInRetry : ob.signIn}
              </Button>
              <span className="text-small text-fg-2">{ob.signInOpens}</span>
            </div>
          ))}
        {auth === 'key' &&
          (saved ? (
            <Ok>{ob.keySaved(keyName(saved))}</Ok>
          ) : (
            <form
              className="flex flex-col gap-1"
              onSubmit={(e) => {
                e.preventDefault()
                void saveKey()
              }}
            >
              <label htmlFor="wiz-key" className="font-medium">
                {ob.keyLabel}
              </label>
              <div className="flex gap-2">
                <NativeSelect aria-label={ob.keyProvider} value={keyProvider} onChange={(e) => setKeyProvider(e.target.value)} className="w-40">
                  {KEY_PROVIDERS.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name}
                    </option>
                  ))}
                </NativeSelect>
                <Input
                  id="wiz-key"
                  type="password"
                  autoComplete="off"
                  placeholder={KEY_PROVIDERS.find((p) => p.id === keyProvider)?.placeholder}
                  value={key}
                  onChange={(e) => setKey(e.target.value)}
                  className="flex-1"
                />
                <Button type="submit" variant="primary" disabled={!running || !key.trim()}>
                  {ob.keySave}
                </Button>
              </div>
              <span className="text-small text-fg-2">{ob.keyHelp}</span>
              {keyed.length > 0 && <Ok>{keyed.map((p) => ob.keySaved(p.name)).join(' · ')}</Ok>}
            </form>
          ))}
        {auth === 'local' && (
          <div className="flex flex-col gap-1">
            {local?.models.length ? <Ok>{`${ob.localFound} · ${local.models[0]}`}</Ok> : <p className="m-0">{ob.localMissing}</p>}
            <p className="m-0 text-small text-fg-2">{ob.localNote}</p>
          </div>
        )}
      </div>
      <Failure error={error} />
      {foot(ready)}
    </>
  )
}

function ModelStep({
  models,
  value,
  onChange,
  foot,
}: {
  models: ModelList | null
  value: string | null
  onChange: (m: string) => void
  foot: Foot
}) {
  const { options } = defaultModelChoice(models)
  const usable = options.filter((o) => o.usable).slice(0, 5)
  const [error, setError] = useState<HumanError | null>(null)
  const pick = async (m: string) => {
    setError(null)
    try {
      const s = await invoke('set_default_model', { model: m })
      onChange(s.default_model ?? m)
    } catch (e) {
      setError(describeError(e))
    }
  }
  // the first usable model is the recommendation: chosen when nothing is set yet
  useEffect(() => {
    if (!value && usable[0]) void Promise.resolve(usable[0].value).then(pick)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [value, usable[0]?.value])
  return (
    <>
      <h2 tabIndex={-1}>{ob.modelTitle}</h2>
      <p className="lead">{ob.modelLead}</p>
      {usable.length === 0 && <p className="m-0">{ob.modelNone}</p>}
      <div role="group" aria-label={ob.modelTitle}>
        {usable.map((o, i) => (
          <Choice
            key={o.value}
            pressed={value === o.value}
            onClick={() => void pick(o.value)}
            icon={<Icon name={o.value.startsWith(`${LOCAL}/`) ? 'models' : 'chat'} size={16} />}
            title={o.label}
            hint={i === 0 ? ob.modelRecommended : o.value}
            badge={<Tag local={o.value.startsWith(`${LOCAL}/`)} />}
          />
        ))}
      </div>
      <Failure error={error} />
      {foot(Boolean(value))}
    </>
  )
}

function ModulesStep({
  modules,
  setModules,
  calendar,
  setCalendar,
  foot,
}: {
  modules: ModuleInfo[] | null
  setModules: (m: ModuleInfo[]) => void
  calendar: boolean | null
  setCalendar: (c: boolean) => void
  foot: Foot
}) {
  const [error, setError] = useState<HumanError | null>(null)
  const [asking, setAsking] = useState<'explain' | 'waiting' | null>(null)
  const prod = modules?.find((m) => m.id === PRODUCTIVITY)
  const goals = prod?.parts.find((p) => p.id === GOALS_PART)
  const toggle = async (part: string | null, enabled: boolean) => {
    setError(null)
    try {
      await invoke('set_module', { id: PRODUCTIVITY, part, enabled })
      setModules((await invoke('list_modules')).modules)
    } catch (e) {
      setError(describeError(e))
    }
  }
  const connect = async () => {
    setError(null)
    setAsking('waiting')
    try {
      await invoke('calendar_connect_eventkit')
      setCalendar(true)
    } catch (e) {
      setError(describeError(e))
    } finally {
      setAsking(null)
    }
  }
  const row = (title: string, hint: string, ctl: ReactNode, testId?: string) => (
    <div className="setting" data-testid={testId}>
      <div className="txt">
        <b>{title}</b>
        <span className="hint">{hint}</span>
      </div>
      <div className="ctl">{ctl}</div>
    </div>
  )
  return (
    <>
      <h2 tabIndex={-1}>{ob.modTitle}</h2>
      <p className="lead">{ob.modLead}</p>
      {prod &&
        row(
          ob.modTasks,
          ob.modTasksHint,
          <Switch aria-label={ob.modTasks} checked={prod.enabled} onCheckedChange={(on) => void toggle(null, on)} />,
          'wiz-mod-tasks',
        )}
      {prod &&
        goals &&
        row(
          ob.modGoals,
          ob.modGoalsHint,
          <Switch aria-label={ob.modGoals} checked={prod.enabled && goals.enabled} disabled={!prod.enabled} onCheckedChange={(on) => void toggle(GOALS_PART, on)} />,
          'wiz-mod-goals',
        )}
      {row(
        ob.calTitle,
        ob.calHint,
        calendar ? (
          <span className="rounded-full bg-success-bg px-2 text-small text-success-fg">{ob.calConnected}</span>
        ) : (
          <Button onClick={() => setAsking('explain')} disabled={asking !== null}>
            {ob.calConnect}
          </Button>
        ),
        'wiz-calendar',
      )}
      {asking === 'explain' && (
        <div className="callout flex flex-col gap-2" data-testid="cal-explain">
          <b>{ob.calAskTitle}</b>
          <span>{ob.calAskText}</span>
          <div className="flex gap-2">
            <Button variant="primary" size="sm" onClick={() => void connect()}>
              {ob.calAskGo}
            </Button>
            <Button variant="ghost" size="sm" onClick={() => setAsking(null)}>
              {ob.calAskLater}
            </Button>
          </div>
        </div>
      )}
      {asking === 'waiting' && (
        <p className="m-0 text-fg-2" role="status">
          {ob.calWaiting}
        </p>
      )}
      {row('Telegram', ob.tgLater, <span className="text-small text-fg-2">{ob.tgLaterWhere}</span>)}
      <Failure error={error} />
      {foot(true)}
    </>
  )
}

function TryStep({
  running,
  answers,
  calendar,
  back,
  finish,
}: {
  running: boolean
  answers: string | null
  calendar: boolean
  back: () => void
  finish: (q?: string) => void
}) {
  return (
    <>
      <h2 tabIndex={-1}>{ob.tryTitle}</h2>
      <p className="lead">{ob.tryLead}</p>
      <div className="try-btns">
        {ob.tries.map(([q, d]) => (
          <button key={q} type="button" className="choice" onClick={() => finish(q)} disabled={!running || !answers}>
            <span className="ic" aria-hidden>
              <Icon name="chat" size={16} />
            </span>
            <span>
              <b>«{q}»</b>
              <span className="d">{d}</span>
            </span>
            <span className="text-fg-2" aria-hidden>
              →
            </span>
          </button>
        ))}
      </div>
      <ul className="check-list mt-5">
        <li className={running ? 'ok-line' : 'text-fg-2'}>{running ? ob.okService : ob.svcInstallHint}</li>
        {answers && <li className="ok-line">{ob.okAnswers(answers)}</li>}
        <li className={calendar ? 'ok-line' : 'text-fg-2'}>{calendar ? ob.okCalendar : ob.noCalendar}</li>
      </ul>
      <div className="wiz-foot">
        <Button variant="ghost" onClick={back}>
          {ob.back}
        </Button>
        <span className="push" />
        <Button variant="primary" onClick={() => finish()}>
          {ob.finish}
        </Button>
      </div>
    </>
  )
}
