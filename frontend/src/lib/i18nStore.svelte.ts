/**
 * Reactive convenience layer over `./i18n.ts`'s `t(key, lang)` /
 * `LANGUAGES`, for components that don't already receive `settings` as a
 * prop (most of the panel views only need a translated header title, not
 * the whole settings object). `./i18n.ts` itself stays a plain, rune-free
 * module — a straight port of the original `LocalizationService.T`, with
 * `lang` passed explicitly by every existing call site — so this file adds
 * the reactivity on top rather than changing that module's shape.
 *
 * `App.svelte` calls `setLanguage(settings.Language)` in an `$effect`,
 * writing this module's `$state`; any component that calls `t(key)`
 * directly in a template expression re-renders when that changes, the
 * same "shared reactive module" pattern Svelte's docs use for cross-
 * component state that isn't tied to one component instance.
 */

import { t as tBase, LANGUAGES } from './i18n'

let lang = $state('en')

/** English text to translation, for the language in use. Loaded when needed. */
let texts = $state.raw<Record<string, string>>({})
const catalogues = import.meta.glob<Record<string, string>>(['./i18n/*.json', '!./i18n/extra.json'], { import: 'default' })

export function getLanguage(): string {
  return lang
}

/** Falls back to English for an unrecognized code (e.g. a language that
 * existed in an older build's settings file and was since removed) rather
 * than propagating a bad value into every `t()` lookup. */
export function setLanguage(code: string | undefined) {
  const next = code && LANGUAGES.some((l) => l.code === code) ? code : 'en'
  if (next === lang) return
  lang = next
  texts = {}
  const load = catalogues[`./i18n/${next}.json`]
  if (!load) return
  load()
    .then((found) => {
      if (lang === next) texts = found
    })
    .catch(() => {
      // English is shown instead.
    })
}

/** The translation of an English text with `{name}` places. Screens do not call
 *  this: `i18n-plugin.mjs` puts it around their texts when the app is built. */
export function tx(key: string, params?: Record<string, unknown>): string {
  const text = texts[key] ?? key
  if (!params) return text
  // One pass, so that a value with braces in it is not filled in again.
  return text.replace(/\{(\w+)\}/g, (whole, name) => (name in params ? String(params[name] ?? '') : whole))
}

/** A label from one of our own tables; anything else stays as it is. */
export function tv<T>(value: T): T | string {
  return typeof value === 'string' ? (texts[value] ?? value) : value
}

/** Convenience over `i18n.ts`'s `t(key, lang, params)`, reading the current
 * language from this module's reactive state instead of requiring every
 * caller to thread `settings.Language` through as a prop. `params` fills
 * `{name}`-style placeholders, e.g. `t('toast.created', { name: pack.name })`. */
export function t(key: string, params?: Record<string, string | number>): string {
  return tBase(key, lang, params)
}

export { LANGUAGES }
