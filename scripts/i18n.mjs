// Lists the English texts of the interface and what each language lacks.
//   node scripts/i18n.mjs                 summary; exit 1 when a catalogue is broken
//   node scripts/i18n.mjs --missing de    the missing texts as JSON
//   node scripts/i18n.mjs --keys          every text as JSON
//   node scripts/i18n.mjs --prune         drops texts that no screen uses any more
import { readdirSync, readFileSync, writeFileSync, existsSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { translate } from '../frontend/i18n-plugin.mjs'

const src = fileURLToPath(new URL('../frontend/src/', import.meta.url))
const dir = join(src, 'lib', 'i18n')
const LANGS = ['es', 'de', 'fr', 'pt', 'zh', 'hi', 'ja', 'id', 'fil']
const seen = new Set(JSON.parse(readFileSync(join(dir, 'extra.json'), 'utf8')))
for (const f of readdirSync(src, { recursive: true })) {
  if (f.endsWith('.svelte')) translate(readFileSync(join(src, f), 'utf8'), f, seen)
}
// Labels of the games come from the backend's catalogue.
const walk = (v) => {
  if (Array.isArray(v)) v.forEach(walk)
  else if (v && typeof v === 'object')
    for (const [k, x] of Object.entries(v)) {
      if (['label', 'hint', 'group', 'description'].includes(k) && typeof x === 'string' && /[a-z]{2}/.test(x)) seen.add(x)
      else walk(x)
    }
}
walk(JSON.parse(readFileSync(new URL('../crates/gl-games/assets/catalog.json', import.meta.url), 'utf8')))
const keys = [...seen].sort()
const load = (l) => (existsSync(join(dir, l + '.json')) ? JSON.parse(readFileSync(join(dir, l + '.json'), 'utf8')) : {})
const names = (s) => new Set([...s.matchAll(/\{(\w+)\}/g)].map((m) => m[1]))

const [flag, lang] = process.argv.slice(2)
if (flag === '--keys') console.log(JSON.stringify(keys, null, 1))
else if (flag === '--missing') {
  const have = load(lang)
  console.log(JSON.stringify(keys.filter((k) => !(k in have)), null, 1))
} else {
  let broken = 0
  console.log(`${keys.length} texts`)
  for (const l of LANGS) {
    const have = load(l)
    if (flag === '--prune') {
      const kept = Object.fromEntries(Object.entries(have).filter(([k]) => seen.has(k)).sort(([a], [b]) => (a < b ? -1 : 1)))
      writeFileSync(join(dir, l + '.json'), JSON.stringify(kept, null, 1) + '\n')
    }
    const bad = Object.entries(have).filter(([k, v]) => typeof v !== 'string' || !v.trim() || [...names(v)].some((n) => !names(k).has(n)) || [...names(k)].some((n) => !/^s\d*$/.test(n) && !names(v).has(n)))
    for (const [k] of bad) console.log(`  ${l}: wrong placeholder or empty: ${k}`)
    broken += bad.length
    console.log(`  ${l}  missing ${keys.filter((k) => !(k in have)).length}, unused ${Object.keys(have).filter((k) => !seen.has(k)).length}`)
  }
  process.exitCode = broken ? 1 : 0
}
