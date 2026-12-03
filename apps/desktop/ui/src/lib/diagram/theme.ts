// Mermaid theme from the design tokens (change add-chat-diagrams, design §3). Mermaid's color
// math (khroma) does not read oklch(), so token values are converted to hex here.

/** `oklch(L% C H)` or `oklch(L C H / a)` as `#rrggbb`; other colors are returned as given. */
export function oklchToHex(value: string): string {
  const m = value.trim().match(/^oklch\(\s*([\d.]+)(%?)\s+([\d.]+)\s+([\d.]+)(?:deg)?\s*(?:\/\s*[\d.%]+\s*)?\)$/i)
  if (!m) return value.trim()
  const L = Number(m[1]) / (m[2] ? 100 : 1)
  const C = Number(m[3])
  const h = (Number(m[4]) * Math.PI) / 180
  const a = C * Math.cos(h)
  const b = C * Math.sin(h)
  const l_ = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3
  const m_ = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3
  const s_ = (L - 0.0894841775 * a - 1.291485548 * b) ** 3
  const lin = [
    4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_,
    -1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_,
    -0.0041960863 * l_ - 0.7034186147 * m_ + 1.707614701 * s_,
  ]
  return (
    '#' +
    lin
      .map((c) => {
        const x = Math.min(1, Math.max(0, c))
        const g = x <= 0.0031308 ? 12.92 * x : 1.055 * x ** (1 / 2.4) - 0.055
        return Math.round(g * 255)
          .toString(16)
          .padStart(2, '0')
      })
      .join('')
  )
}

/** The theme in force: `data-theme` on <html>, else the OS scheme. */
export function resolvedScheme(root: HTMLElement = document.documentElement): 'light' | 'dark' {
  const t = root.dataset.theme
  if (t === 'light' || t === 'dark') return t
  return window.matchMedia?.('(prefers-color-scheme: dark)').matches ? 'dark' : 'light'
}

const TOKENS = {
  surface: '--lh-bg-surface',
  inset: '--lh-bg-inset',
  raised: '--lh-bg-raised',
  border: '--lh-border-subtle',
  borderStrong: '--lh-border-strong',
  text: '--lh-text-primary',
  text2: '--lh-text-secondary',
  accent: '--lh-accent-solid',
  accentText: '--lh-accent-text',
  accentSubtle: '--lh-accent-subtle',
  accentBorder: '--lh-accent-subtle-border',
  onAccent: '--lh-text-on-accent',
  success: '--lh-status-success-solid',
  successBg: '--lh-status-success-bg',
  danger: '--lh-status-danger-solid',
  dangerBg: '--lh-status-danger-bg',
  warningBg: '--lh-status-warning-bg',
  font: '--lh-font-sans',
} as const

export type Palette = Record<keyof typeof TOKENS, string>

/** Token values of the current theme (hex), or null when the tokens are not loaded. */
export function readPalette(root: HTMLElement = document.documentElement): Palette | null {
  const cs = getComputedStyle(root)
  const out = {} as Palette
  for (const [k, v] of Object.entries(TOKENS) as [keyof Palette, string][]) {
    const raw = cs.getPropertyValue(v).trim()
    if (!raw) return null
    out[k] = k === 'font' ? raw : oklchToHex(raw)
  }
  return out
}

/** Mermaid configuration: strict, SVG text labels, `base` theme from the tokens (or Mermaid's
 * own light/dark theme when the tokens are missing). */
export function mermaidConfig(scheme: 'light' | 'dark', p: Palette | null): Record<string, unknown> {
  const common = {
    startOnLoad: false,
    securityLevel: 'strict',
    htmlLabels: false,
    flowchart: { htmlLabels: false },
    gantt: { useWidth: 720, barHeight: 22, fontSize: 12, sectionFontSize: 12 },
  }
  if (!p) return { ...common, theme: scheme === 'dark' ? 'dark' : 'default' }
  return {
    ...common,
    theme: 'base',
    fontFamily: p.font,
    themeVariables: {
      darkMode: scheme === 'dark',
      background: p.surface,
      fontFamily: p.font,
      fontSize: '13px',
      primaryColor: p.accentSubtle,
      primaryTextColor: p.text,
      primaryBorderColor: p.accent,
      secondaryColor: p.inset,
      secondaryTextColor: p.text,
      secondaryBorderColor: p.borderStrong,
      tertiaryColor: p.raised,
      tertiaryTextColor: p.text,
      tertiaryBorderColor: p.border,
      lineColor: p.text2,
      textColor: p.text,
      mainBkg: p.accentSubtle,
      nodeBorder: p.accent,
      clusterBkg: p.inset,
      titleColor: p.text,
      edgeLabelBackground: p.surface,
      // gantt
      sectionBkgColor: p.inset,
      altSectionBkgColor: p.surface,
      sectionBkgColor2: p.inset,
      gridColor: p.border,
      taskBkgColor: p.accentSubtle,
      taskBorderColor: p.accent,
      taskTextColor: p.text,
      taskTextLightColor: p.text,
      taskTextDarkColor: p.text,
      taskTextOutsideColor: p.text,
      taskTextClickableColor: p.accentText,
      activeTaskBkgColor: p.accentBorder,
      activeTaskBorderColor: p.accent,
      doneTaskBkgColor: p.successBg,
      doneTaskBorderColor: p.success,
      critBkgColor: p.dangerBg,
      critBorderColor: p.danger,
      todayLineColor: p.danger,
      // timeline / mindmap sections
      cScale0: p.accentSubtle,
      cScale1: p.successBg,
      cScale2: p.warningBg,
      cScale3: p.dangerBg,
      cScale4: p.inset,
      cScaleLabel0: p.text,
      cScaleLabel1: p.text,
      cScaleLabel2: p.text,
      cScaleLabel3: p.text,
      cScaleLabel4: p.text,
    },
  }
}
