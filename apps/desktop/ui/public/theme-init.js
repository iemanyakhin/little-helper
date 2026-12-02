// Applies the theme saved by src/app/theme.tsx before the first paint (spec: design-system, Theming).
try {
  var t = localStorage.getItem('lh.theme')
  if (t === 'light' || t === 'dark') document.documentElement.dataset.theme = t
} catch (_) {
  // storage unavailable: follow the OS
}
