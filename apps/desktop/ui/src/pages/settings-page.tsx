import { useEffect, useState, type ReactNode } from 'react'
import { useData } from '@/app/data'
import { href } from '@/app/route'
import { useMode } from '@/app/mode'
import { THEMES, useTheme, type Theme } from '@/app/theme'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { NativeSelect } from '@/components/ui/native-select'
import { Switch } from '@/components/ui/switch'
import { invoke, type ModuleInfo, type ShortcutStatus } from '@/lib/api'
import { commandError, modelOptions } from '@/lib/chat/format'
import { t } from '@/strings'
import { productivityOf } from '@/lib/reminders'
import {
  BackupSection,
  ErrorLine,
  LanguageRow,
  McpSection,
  VoiceSection,
  NudgesSection,
  Row,
  ScheduleRows,
} from './settings-sections'
import { KeysTelegramSection, RerunRow, ServiceSection } from './settings-keys'
import type { DaemonStatus } from '@/lib/api'
import { ob } from '@/strings-onboarding'

/**
 * Settings, basic page: the default model and providers, the quick ask shortcut (as the
 * legacy settings dialog), modules from `/v1/modules` with their on/off switches, and the
 * view (mode, theme).
 */
export function SettingsPage({ section: initial, onUpdated }: { section?: string; onUpdated?: (s: DaemonStatus) => void } = {}) {
  const { models, settings, setSettings, reloadModels } = useData()
  const [shortcut, setShortcut] = useState<ShortcutStatus | null>(null)
  const [shortcutText, setShortcutText] = useState('')
  const [shortcutError, setShortcutError] = useState<string | null>(null)
  const [modelError, setModelError] = useState<string | null>(null)
  // The open section lives in the address (`#/settings/<section>`), not in component state:
  // the menu, the body, ⌘K deep links, reload and Back always agree (a local copy of the
  // section drifted from the address and the menu kept «Общие» highlighted).
  const section = initial ?? 'general'
  const setSection = (id: string) => {
    const next = href({ page: 'settings', section: id })
    if (window.location.hash === next) return
    // pushState + an explicit hashchange: the route updates in this click (a plain hash
    // assignment notifies asynchronously), Back still returns to the previous section
    window.history.pushState(null, '', next)
    window.dispatchEvent(new HashChangeEvent('hashchange'))
  }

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

  const general = (
    <>
      <LanguageRow />
      <View />
      <RerunRow />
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
        <p className="m-0 pt-2 text-small text-fg-2" role="status">
          {shortcut.registered ? `${shortcut.shortcut}: ${t.shortcutOk}` : `${t.shortcutFailed}: ${shortcut.error ?? ''}`}
          {shortcut.registered && shortcut.error ? ` · ${t.shortcutFailed}: ${shortcut.error}` : ''}
        </p>
      )}
      {shortcutError && <ErrorLine text={shortcutError} />}
    </>
  )

  const modelsBody = (
    <>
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
      <ul className="m-0 list-none p-0" aria-label={t.settingsProviders}>
        {(models?.providers ?? []).map((p) => (
          <li key={p.id} className="setting">
            <div className="txt">
              <b>{p.id}</b>
              {p.models.length > 0 && <span className="hint">{p.models.slice(0, 3).join(' · ')}</span>}
            </div>
            <div className="ctl">
              <Badge variant={p.key === 'ok' || p.key === 'signed_in' || p.key === 'not_needed' ? 'success' : 'neutral'}>
                <span className="sr-only">{`${p.id}: `}</span>
                {t.keyState[p.key] ?? p.key}
              </Badge>
            </div>
          </li>
        ))}
      </ul>
    </>
  )

  const SECTIONS: [string, string, ReactNode][] = [
    ['general', t.settingsGeneral, general],
    ['modules', t.settingsModules, <Modules key="m" />],
    ['reminders', t.setReminders, <NudgesSection key="r" />],
    ['models', t.settingsModels, modelsBody],
    ['keys', ob.keysSection, <KeysTelegramSection key="keys" />],
    ['service', ob.svcSection, <ServiceSection key="svc" onUpdated={onUpdated} />],
    ['voice', t.setVoice, <VoiceSection key="voice" />],
    ['backup', t.setBackup, <BackupSection key="b" />],
    ['mcp', t.setMcp, <McpSection key="mcp" />],
  ]
  const current = SECTIONS.find((x) => x[0] === section) ?? SECTIONS[0]

  return (
    <div className="lh-settings">
      <nav className="lh-settings-nav" aria-label={t.settingsSections}>
        {SECTIONS.map(([id, title]) => (
          <button
            key={id}
            type="button"
            className="nav-item"
            aria-current={id === current[0] ? 'page' : undefined}
            onClick={() => setSection(id)}
          >
            <span className="label">{title}</span>
          </button>
        ))}
      </nav>
      <div className="lh-settings-body">
        <h1 className="t-title mb-3">
          <span className="sr-only">{t.settingsTitle}: </span>
          {current[1]}
        </h1>
        {current[2]}
      </div>
    </div>
  )
}

function Modules() {
  const { settings, setSettings } = useData()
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
    <section aria-label={t.settingsModules}>
      <p className="mt-0 mb-1 text-fg-2">{t.settingsModulesLead}</p>
      {error && <ErrorLine text={error} />}
      {restart.length > 0 && <p className="m-0 text-small text-warning-fg">{t.restartRequired(restart.join(', '))}</p>}
      {modules?.map((m) => (
        <div key={m.id} data-testid={`module-${m.id}`}>
          <Row title={m.title} hint={m.description}>
            <Switch
              aria-label={m.title}
              checked={m.enabled}
              onCheckedChange={(on) => void toggle(m.id, null, on)}
            />
          </Row>
          {m.parts.length > 0 && (
            <div className="flex flex-col" aria-label={t.moduleParts} role="group">
              {m.parts.map((p) => (
                <label key={p.id} className="setting sub">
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
      {productivityOf(settings).enabled && <ScheduleRows />}
    </section>
  )
}

const THEME_LABEL: Record<Theme, string> = { system: t.themeSystem, light: t.themeLight, dark: t.themeDark }

function View() {
  const [mode, setMode] = useMode()
  const [theme, setTheme] = useTheme()
  return (
    <>
      <Row title={t.modeTitle} hint={t.modeHint}>
        <div className="seg" role="group" aria-label={t.modeTitle}>
          {(['simple', 'extended'] as const).map((m) => (
            <button key={m} type="button" aria-pressed={mode === m} onClick={() => setMode(m)}>
              {m === 'simple' ? t.modeSimple : t.modeExtended}
            </button>
          ))}
        </div>
      </Row>
      <Row title={t.themeLabel} hint={t.themeHint}>
        <div className="seg" role="group" aria-label={t.themeLabel}>
          {THEMES.map((th: Theme) => (
            <button key={th} type="button" aria-pressed={theme === th} onClick={() => setTheme(th)}>
              {THEME_LABEL[th]}
            </button>
          ))}
        </div>
      </Row>
    </>
  )
}
