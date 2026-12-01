import { useEffect, useState, type ReactNode } from 'react'
import { useData } from '@/app/data'
import { useMode } from '@/app/mode'
import { THEMES, useTheme, type Theme } from '@/app/theme'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Switch } from '@/components/ui/switch'
import { invoke, type ModuleInfo, type ShortcutStatus } from '@/lib/api'
import { commandError, modelOptions } from '@/lib/chat/format'
import { t } from '@/strings'

/**
 * Settings, basic page: the default model and providers, the quick ask shortcut (as the
 * legacy settings dialog), modules from `/v1/modules` with their on/off switches, and the
 * view (mode, theme).
 */
export function SettingsPage() {
  const { models, settings, setSettings, reloadModels } = useData()
  const [shortcut, setShortcut] = useState<ShortcutStatus | null>(null)
  const [shortcutText, setShortcutText] = useState('')
  const [shortcutError, setShortcutError] = useState<string | null>(null)
  const [modelError, setModelError] = useState<string | null>(null)

  useEffect(() => {
    void reloadModels()
    invoke('get_shortcut')
      .then((s) => {
        setShortcut(s)
        setShortcutText(s.shortcut)
      })
      .catch((e) => setShortcutError(commandError(e)))
  }, [reloadModels])

  const opts = modelOptions(models)
  if (settings.default_model && !opts.some((o) => o.value === settings.default_model))
    opts.unshift({ value: settings.default_model, label: settings.default_model, key: '' })

  const saveShortcut = async () => {
    try {
      setShortcutError(null)
      setShortcut(await invoke('set_shortcut', { shortcut: shortcutText }))
    } catch (e) {
      setShortcutError(commandError(e))
    }
  }

  return (
    <div className="mx-auto max-w-(--lh-size-content-max) px-8 pt-7 pb-12">
      <h1 className="m-0 text-title font-semibold">{t.settingsTitle}</h1>
      <p className="mt-1 mb-6 text-fg-2">{t.settingsLead}</p>

      <Section title={t.settingsModels}>
        <Row title={t.settingsDefaultModel} hint={t.settingsDefaultModelHint}>
          <NativeSelect
            aria-label={t.settingsDefaultModel}
            value={settings.default_model ?? ''}
            onChange={async (e) => {
              try {
                setModelError(null)
                setSettings(await invoke('set_default_model', { model: e.target.value }))
              } catch (err) {
                setModelError(commandError(err))
              }
            }}
          >
            {!settings.default_model && <option value="">—</option>}
            {opts.map((o) => (
              <option key={o.value} value={o.value}>
                {o.label}
              </option>
            ))}
          </NativeSelect>
        </Row>
        {modelError && <ErrorLine text={modelError} />}
        <Row title={t.settingsProviders}>
          <ul className="m-0 list-none p-0 text-small text-fg-2" aria-label={t.settingsProviders}>
            {(models?.providers ?? []).map((p) => (
              <li key={p.id}>
                {p.id}: {t.keyState[p.key] ?? p.key}
              </li>
            ))}
          </ul>
        </Row>
      </Section>

      <Section title={t.quickLabel}>
        <Row title={t.settingsShortcut} hint={t.settingsShortcutHint}>
          <form
            className="flex gap-2"
            onSubmit={(e) => {
              e.preventDefault()
              void saveShortcut()
            }}
          >
            <Input
              aria-label={t.settingsShortcut}
              value={shortcutText}
              onChange={(e) => setShortcutText(e.target.value)}
              autoComplete="off"
              className="w-48 font-mono"
            />
            <Button type="submit">{t.save}</Button>
          </form>
        </Row>
        {shortcut && (
          <p className="m-0 pb-3 text-small text-fg-2" role="status">
            {shortcut.registered
              ? `${shortcut.shortcut}: ${t.shortcutOk}`
              : `${t.shortcutFailed}: ${shortcut.error ?? ''}`}
            {shortcut.registered && shortcut.error ? ` · ${t.shortcutFailed}: ${shortcut.error}` : ''}
          </p>
        )}
        {shortcutError && <ErrorLine text={shortcutError} />}
      </Section>

      <Modules />
      <View />
    </div>
  )
}

function Modules() {
  const { setSettings } = useData()
  const [modules, setModules] = useState<ModuleInfo[] | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [restart, setRestart] = useState<string[]>([])

  useEffect(() => {
    invoke('list_modules')
      .then((l) => setModules(l.modules))
      .catch((e) => setError(commandError(e)))
  }, [])

  const toggle = async (id: string, part: string | null, enabled: boolean) => {
    try {
      setError(null)
      const v = await invoke('set_module', { id, part, enabled })
      setSettings(v)
      setRestart(v.restart_required ?? [])
      setModules((await invoke('list_modules')).modules)
    } catch (e) {
      setError(commandError(e))
    }
  }

  return (
    <Section title={t.settingsModules} lead={t.settingsModulesLead}>
      {error && <ErrorLine text={error} />}
      {restart.length > 0 && <p className="m-0 text-small text-warning-fg">{t.restartRequired(restart.join(', '))}</p>}
      {modules?.map((m) => (
        <div key={m.id} data-testid={`module-${m.id}`} className="border-b border-line py-3 last:border-b-0">
          <Row title={m.title} hint={m.description}>
            <Switch
              aria-label={m.title}
              checked={m.enabled}
              onCheckedChange={(on) => void toggle(m.id, null, on)}
            />
          </Row>
          {m.parts.length > 0 && (
            <div className="ml-4 flex flex-col gap-1 border-l border-line pl-4" aria-label={t.moduleParts} role="group">
              {m.parts.map((p) => (
                <label key={p.id} className="flex items-center justify-between gap-3 text-body">
                  <span className={m.enabled ? '' : 'text-fg-2'}>{p.title}</span>
                  <Switch
                    aria-label={`${m.title}: ${p.title}`}
                    checked={p.enabled}
                    disabled={!m.enabled}
                    onCheckedChange={(on) => void toggle(m.id, p.id, on)}
                  />
                </label>
              ))}
            </div>
          )}
        </div>
      ))}
    </Section>
  )
}

const THEME_LABEL: Record<Theme, string> = { system: t.themeSystem, light: t.themeLight, dark: t.themeDark }

function View() {
  const [mode, setMode] = useMode()
  const [theme, setTheme] = useTheme()
  return (
    <Section title={t.settingsView}>
      <Row title={t.modeLabel} hint={t.modeHint}>
        <Switch
          aria-label={t.modeLabel}
          checked={mode === 'extended'}
          onCheckedChange={(on) => setMode(on ? 'extended' : 'simple')}
        />
      </Row>
      <Row title={t.themeLabel}>
        <NativeSelect aria-label={t.themeLabel} value={theme} onChange={(e) => setTheme(e.target.value as Theme)}>
          {THEMES.map((th) => (
            <option key={th} value={th}>
              {THEME_LABEL[th]}
            </option>
          ))}
        </NativeSelect>
      </Row>
    </Section>
  )
}

function Section({ title, lead, children }: { title: string; lead?: string; children: ReactNode }) {
  return (
    <section className="mb-6 rounded-md border border-line bg-surface px-4 py-3" aria-label={title}>
      <h2 className="m-0 text-body-lg font-semibold">{title}</h2>
      {lead && <p className="mt-1 mb-0 text-small text-fg-2">{lead}</p>}
      <div className="mt-2 flex flex-col">{children}</div>
    </section>
  )
}

function Row({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <div className="flex items-center justify-between gap-4 py-2">
      <div className="flex min-w-0 flex-col">
        <span className="font-medium">{title}</span>
        {hint && <span className="text-small text-fg-2">{hint}</span>}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  )
}

function ErrorLine({ text }: { text: string }) {
  return (
    <p role="alert" className="m-0 py-1 text-small text-danger-fg">
      {text}
    </p>
  )
}
