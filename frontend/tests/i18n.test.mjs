import test from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { translate } from '../i18n-plugin.mjs'

const run = (code) => {
  const seen = new Set()
  return { code: translate(code, 'X.svelte', seen)?.code ?? '', keys: [...seen] }
}

test('text with values is one message, and keeps the spaces around it', () => {
  const r = run('<b> Remove {mod.name} from {list.length} </b>')
  assert.deepEqual(r.keys, ['Remove {name} from {count}'])
  assert.match(r.code, /<b> \{__tx\("Remove \{name\} from \{count\}", \{ "name": \(mod\.name\), "count": \(list\.length\) \}\)\} <\/b>/)
})

test('attributes, choices, toasts and labels are found', () => {
  const r = run(`<script lang="ts">
  const tabs = [{ id: 'all', label: 'All mods' }]
  function save() { onToast(\`Added \${name}.\`, 'success') }
</script>
<button aria-label="Close {n}" title={busy ? 'Saving' : 'Save it'}>{tabs[0].label}</button>`)
  assert.deepEqual(r.keys.sort(), ['Added {name}.', 'All mods', 'Close {n}', 'Save it', 'Saving'])
  assert.match(r.code, /__tv\(tabs\[0\]\.label\)/)
  assert.match(r.code, /onToast\(__tx\("Added \{name\}\."/)
})

test('code, names, icons, comparisons and option values stay as they are', () => {
  for (const code of [
    '<code>Some code</code>',
    '<b>Minecraft</b>',
    '<i class="fa-solid Big">{x}</i>',
    '<b class:on={tab === \'All mods\'}>{n} MB</b>',
    '<select><option>Easy mode</option></select>',
  ]) assert.deepEqual(run(code), { code: '', keys: [] }, code)
})

test('the catalogues are valid and hold no unknown placeholder', () => {
  const r = spawnSync(process.execPath, [fileURLToPath(new URL('../../scripts/i18n.mjs', import.meta.url))], { encoding: 'utf8' })
  assert.equal(r.status, 0, r.stdout + r.stderr)
})
