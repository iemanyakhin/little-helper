import { useCallback, useEffect, useRef, useState } from 'react'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { toast } from '@/components/ui/toast'
import { Extended } from '@/app/mode'
import { navigate } from '@/app/route'
import { UpdateServiceButton } from '@/components/lh/service-update'
import { invoke, type DaemonStatus } from '@/lib/api'
import { commandError } from '@/lib/chat/format'
import { KEY_PROVIDERS, TELEGRAM_ACCOUNT, setOnboardingDone, type ChatgptStatus, type ServiceInfo, type TelegramLink } from '@/lib/onboarding'
import { momentText, type TelegramStatus } from '@/lib/reminders'
import { ob } from '@/strings-onboarding'
import { ErrorLine, Row } from './settings-sections'

// Settings → «Ключи и Telegram» and «Служба и обновления» (changes add-settings-secrets-telegram,
// add-in-app-service-update; prototype v2 settings.html). Secret values only go to the daemon;
// the screen shows presence, never a value.

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text)
    return true
  } catch {
    // WebKit without clipboard permission: the old way, inside the click
    const area = document.createElement('textarea')
    area.value = text
    area.setAttribute('readonly', '')
    area.style.position = 'fixed'
    area.style.opacity = '0'
    document.body.append(area)
    area.select()
    const ok = document.execCommand?.('copy') ?? false
    area.remove()
    return ok
  }
}

/** One provider key: presence, add/replace in place, remove. */
function KeyRow({
  id,
  name,
  short,
  placeholder,
  present,
  onChanged,
}: {
  id: string
  name: string
  short: string
  placeholder: string
  present: boolean
  onChanged: () => void
}) {
  const [editing, setEditing] = useState(false)
  const [value, setValue] = useState('')
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const save = async () => {
    if (!value.trim()) return
    setBusy(true)
    setError(null)
    try {
      await invoke('secret_set', { account: id, value })
      setValue('')
      setEditing(false)
      toast({ title: ob.keyStored(name), variant: 'success' })
      onChanged()
    } catch (e) {
      setError(commandError(e))
    } finally {
      setBusy(false)
    }
  }
  const remove = async () => {
    setBusy(true)
    setError(null)
    try {
      await invoke('secret_delete', { account: id })
      toast({ title: ob.keyRemoved(name) })
      onChanged()
    } catch (e) {
      setError(commandError(e))
    } finally {
      setBusy(false)
    }
  }
  return (
    <div className="key-row" data-testid={`key-${id}`}>
      <span className="ic" aria-hidden>
        {short}
      </span>
      <div>
        <b>{name}</b>
        <small>{present ? ob.keySet : ob.keyMissing}</small>
      </div>
      <div className="flex gap-2">
        {present ? (
          <>
            <Button size="sm" onClick={() => setEditing(true)} aria-label={`${ob.keyReplace}: ${name}`}>
              {ob.keyReplace}
            </Button>
            <Button size="sm" variant="danger" onClick={() => void remove()} disabled={busy} aria-label={`${ob.keyRemove}: ${name}`}>
              {ob.keyRemove}
            </Button>
          </>
        ) : (
          <Button size="sm" onClick={() => setEditing(true)} aria-label={`${ob.keyAdd}: ${name}`}>
            {ob.keyAdd}
          </Button>
        )}
      </div>
      {editing && (
        <form
          className="edit"
          onSubmit={(e) => {
            e.preventDefault()
            void save()
          }}
        >
          <Input
            type="password"
            aria-label={ob.keyInput(name)}
            placeholder={placeholder}
            autoComplete="off"
            value={value}
            onChange={(e) => setValue(e.target.value)}
            className="min-w-48 flex-1"
            autoFocus
          />
          <Button type="submit" variant="primary" size="sm" disabled={busy || !value.trim()}>
            {ob.keySave}
          </Button>
          <Button type="button" variant="ghost" size="sm" onClick={() => setEditing(false)}>
            {ob.keyCancel}
          </Button>
          <span className="basis-full text-small text-fg-2">
            {ob.keyGoes} {ob.keyFirstAsk}
          </span>
        </form>
      )}
      {error && (
        <div className="col-span-full">
          <ErrorLine text={error} />
        </div>
      )}
    </div>
  )
}

/** Paste the bot token, pair by QR / deep link, status, unpair. */
function TelegramPart() {
  const [status, setStatus] = useState<TelegramStatus | null>(null)
  const [link, setLink] = useState<TelegramLink | null>(null)
  const [token, setToken] = useState('')
  const [replacing, setReplacing] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const live = useRef(true)

  const load = useCallback(async () => {
    try {
      const s = await invoke('telegram_status')
      if (live.current) setStatus(s)
      return s
    } catch (e) {
      if (live.current) setError(commandError(e))
      return null
    }
  }, [])

  useEffect(() => {
    live.current = true
    void Promise.resolve().then(load)
    return () => {
      live.current = false
    }
  }, [load])

  const newCode = useCallback(async () => {
    try {
      setError(null)
      setLink(await invoke('telegram_link'))
    } catch (e) {
      setError(commandError(e))
    }
  }, [])

  // a token and no owner: show the pairing code at once
  const needsPairing = Boolean(status?.token_set && !status.paired)
  useEffect(() => {
    if (needsPairing && !link) void Promise.resolve().then(newCode)
  }, [needsPairing, link, newCode])

  // while the code waits: poll until the phone pressed «Запустить»
  useEffect(() => {
    if (!link || status?.paired) return
    const timer = setInterval(async () => {
      const s = await load()
      if (s?.paired) {
        setLink(null)
        toast({ title: ob.tgPairedToast, variant: 'success' })
      }
    }, 2000)
    return () => clearInterval(timer)
  }, [link, status?.paired, load])

  const saveToken = async () => {
    if (!token.trim()) return
    setBusy(true)
    setError(null)
    try {
      await invoke('secret_set', { account: TELEGRAM_ACCOUNT, value: token })
      await invoke('set_setting', { key: 'telegram.enabled', value: true })
      setToken('')
      setReplacing(false)
      setLink(null)
      await load()
    } catch (e) {
      setError(commandError(e))
    } finally {
      setBusy(false)
    }
  }

  const unpair = async () => {
    setBusy(true)
    try {
      await invoke('telegram_unpair')
      toast({ title: ob.tgUnpaired })
      setLink(null)
      await load()
    } catch (e) {
      setError(commandError(e))
    } finally {
      setBusy(false)
    }
  }

  const copy = async (text: string) => toast({ title: (await copyText(text)) ? ob.tgCopied : commandError({ code: 'failed', message: 'copy' }) })

  const step = !status?.token_set || replacing ? 1 : status.paired ? 3 : 2
  const bot = status?.bot?.username ?? link?.bot_username ?? null

  return (
    <section aria-labelledby="tg-title" className="section">
      <div className="section-head">
        <h2 id="tg-title" className="t-section">
          {ob.tgTitle}
        </h2>
        {status && (
          <Badge variant={step === 3 ? 'success' : step === 2 ? 'info' : 'neutral'} data-testid="tg-step">
            {step === 3 ? ob.tgWorks : ob.tgStep(step)}
          </Badge>
        )}
      </div>
      {status && step === 1 && (
        <form
          className="flex flex-col gap-1"
          onSubmit={(e) => {
            e.preventDefault()
            void saveToken()
          }}
        >
          <label htmlFor="tg-token" className="font-medium">
            {ob.tgToken}
          </label>
          <div className="flex gap-2">
            <Input
              id="tg-token"
              type="password"
              placeholder={ob.tgTokenPlaceholder}
              autoComplete="off"
              value={token}
              onChange={(e) => setToken(e.target.value)}
              className="flex-1"
            />
            <Button type="submit" variant="primary" disabled={busy || !token.trim()}>
              {ob.tgSave}
            </Button>
          </div>
          <span className="text-small text-fg-2">{ob.tgTokenHelp}</span>
        </form>
      )}
      {status && step === 2 && (
        <div className="pair" data-testid="tg-pairing">
          {link?.qr_svg ? (
            // the SVG comes from the Rust side (qrcode crate), not from the daemon or the user
            <div className="qr" role="img" aria-label={ob.tgQr(bot ?? '')} dangerouslySetInnerHTML={{ __html: link.qr_svg }} />
          ) : (
            <div className="qr" aria-hidden />
          )}
          <div className="min-w-0">
            <b>{bot ? ob.tgPairTitle(bot) : ob.tgPairTitleNoBot}</b>
            <ol>
              {ob.tgPairSteps.map((s) => (
                <li key={s}>{s}</li>
              ))}
            </ol>
            {link?.link && (
              <div className="code-box">
                <span data-testid="tg-link">{link.link.replace(/^https:\/\//, '')}</span>
                <Button size="sm" variant="ghost" onClick={() => void copy(link.link ?? '')}>
                  {ob.tgCopy}
                </Button>
              </div>
            )}
            <p className="my-2 text-small text-fg-2">
              {ob.tgCodeNote} {link && !link.link ? ob.tgCodeManual(link.code) : ''}
              {link && <> · {momentText(link.expires_at)}</>}
            </p>
            <div className="flex items-center gap-2">
              <span className="text-fg-2" role="status">
                <span className="dot ok" aria-hidden /> {ob.tgWaiting}
              </span>
              <Button size="sm" className="ml-auto" onClick={() => void newCode()}>
                {ob.tgNewCode}
              </Button>
            </div>
          </div>
        </div>
      )}
      {status && step === 3 && (
        <Row
          title={ob.tgPaired(status.owner?.name ?? '')}
          hint={ob.tgPairedSince(bot, status.owner?.paired_at ? momentText(status.owner.paired_at) : '—')}
        >
          <Button size="sm" variant="danger" onClick={() => void unpair()} disabled={busy}>
            {ob.tgUnpair}
          </Button>
        </Row>
      )}
      {status?.token_set && !replacing && (
        <Row title={ob.tgToken} hint={status.bot ? `@${status.bot.username}` : (status.bot_error ?? undefined)}>
          <Button size="sm" onClick={() => setReplacing(true)}>
            {ob.tgReplaceToken}
          </Button>
        </Row>
      )}
      {status && (status.bot_error || status.last_error) && (
        <Extended>
          <p className="m-0 py-1 text-small text-warning-fg">
            {ob.tgBotError}: {status.bot_error ?? status.last_error}
          </p>
        </Extended>
      )}
      {error && <ErrorLine text={error} />}
    </section>
  )
}

/** Settings → «Ключи и Telegram». */
export function KeysTelegramSection() {
  const [present, setPresent] = useState<Record<string, boolean> | null>(null)
  const [chatgpt, setChatgpt] = useState<ChatgptStatus | null>(null)
  const [error, setError] = useState<string | null>(null)

  const load = useCallback(async () => {
    try {
      const l = await invoke('secrets_presence', { accounts: KEY_PROVIDERS.map((p) => p.id) })
      setPresent(Object.fromEntries(l.secrets.map((s) => [s.account, s.present])))
    } catch (e) {
      setError(commandError(e))
    }
    invoke('chatgpt_status').then(setChatgpt, () => setChatgpt(null))
  }, [])

  useEffect(() => {
    void Promise.resolve().then(load)
  }, [load])

  const who = chatgpt?.accounts.find((a) => a.active)
  return (
    <section aria-label={ob.keysSection}>
      <p className="mt-0 mb-1 text-fg-2">{ob.keysLead}</p>
      <section aria-labelledby="keys-title" className="section">
        <h2 id="keys-title" className="t-section">
          {ob.keysTitle}
        </h2>
        {chatgpt && (
          <Row title={ob.chatgptRow} hint={chatgpt.signed_in && who ? ob.chatgptIn(who.email ?? who.label) : ob.chatgptOut}>
            {chatgpt.signed_in ? <Badge variant="success">{ob.tgWorks}</Badge> : (
              <Button size="sm" onClick={() => navigate({ page: 'welcome' })}>
                {ob.signIn}
              </Button>
            )}
          </Row>
        )}
        {present &&
          KEY_PROVIDERS.map((p) => <KeyRow key={p.id} {...p} present={Boolean(present[p.id])} onChanged={() => void load()} />)}
        {error && <ErrorLine text={error} />}
      </section>
      <TelegramPart />
    </section>
  )
}

/** Settings → «Служба и обновления». */
export function ServiceSection({ onUpdated }: { onUpdated?: (s: DaemonStatus) => void }) {
  const [info, setInfo] = useState<ServiceInfo | null>(null)
  const [error, setError] = useState<string | null>(null)
  const load = useCallback(() => {
    invoke('service_info').then(setInfo, (e) => setError(commandError(e)))
  }, [])
  useEffect(() => {
    void Promise.resolve().then(load)
  }, [load])
  const s = info?.status
  return (
    <section aria-label={ob.svcSection}>
      <p className="mt-0 mb-3 text-fg-2">{ob.svcSectionLead}</p>
      {info && s && (
        <>
          <Row title={ob.svcState} hint={ob.svcStateText(s.running, s.version ?? null, info.app_version)}>
            <Badge variant={!s.running ? 'neutral' : s.outdated ? 'warning' : 'success'} data-testid="svc-badge">
              {!s.running ? ob.svcStopped : s.outdated ? ob.svcHasUpdate : ob.svcFresh}
            </Badge>
          </Row>
          {s.running && s.outdated && (
            <Row title={ob.svcWhatsNew} hint={ob.bannerText((s.missing ?? []).length)}>
              <UpdateServiceButton
                onUpdated={(st) => {
                  load()
                  onUpdated?.(st)
                }}
              />
            </Row>
          )}
          {!info.installed && (
            <Row title={ob.svcInstallRow} hint={ob.svcInstallHint}>
              <Button size="sm" variant="primary" onClick={() => navigate({ page: 'welcome' })}>
                {ob.rerunOpen}
              </Button>
            </Row>
          )}
          <Extended>
            <Row
              title={ob.svcDetails}
              hint={
                <span className="font-mono">
                  {info.program ?? '—'}
                  {info.pid ? ` · pid ${info.pid}` : ''} · api {s.api ?? '—'}
                  {s.missing?.length ? ` · missing: ${s.missing.join(', ')}` : ''}
                </span>
              }
            >
              {null}
            </Row>
          </Extended>
          <p className="mt-4 mb-0 text-small text-fg-2">{ob.svcWhy}</p>
        </>
      )}
      {error && <ErrorLine text={error} />}
    </section>
  )
}

/** Settings → General: open the wizard again. */
export function RerunRow() {
  return (
    <Row title={ob.rerun} hint={ob.rerunRowHint}>
      <Button
        size="sm"
        onClick={() => {
          setOnboardingDone(false)
          navigate({ page: 'welcome' })
        }}
      >
        {ob.rerunOpen}
      </Button>
    </Row>
  )
}
