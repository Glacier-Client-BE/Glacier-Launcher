// node --test tests/   (from frontend/)
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { build } from 'esbuild'

/** The disk, as the backend sees it, plus every patch it was sent. */
const backend = { disk: {}, patches: [], failNext: false }
globalThis.__invoke = async (cmd, { patch }) => {
  assert.equal(cmd, 'patch_settings')
  backend.patches.push(patch)
  await new Promise((r) => setTimeout(r, 5))
  if (backend.failNext) {
    backend.failNext = false
    throw new Error('disk full')
  }
  backend.disk = { ...backend.disk, ...patch }
  return structuredClone(backend.disk)
}

const { outputFiles } = await build({
  entryPoints: ['src/lib/settingsStore.ts'],
  bundle: true,
  format: 'esm',
  write: false,
  plugins: [
    {
      name: 'fake-tauri',
      setup(b) {
        b.onResolve({ filter: /^@tauri-apps\/api\/core$/ }, () => ({ path: 'core', namespace: 'fake' }))
        b.onLoad({ filter: /.*/, namespace: 'fake' }, () => ({ contents: 'export const invoke = (...a) => globalThis.__invoke(...a)' }))
      },
    },
  ],
})
const { SettingsSaver, diffSettings, pickSettings } = await import(
  'data:text/javascript;base64,' + Buffer.from(outputFiles[0].text).toString('base64')
)

function reset(disk) {
  Object.assign(backend, { disk, patches: [], failNext: false })
}

test('an old copy in the window cannot undo what the backend saved since', async () => {
  const window = { Edition: 'bedrock', DiscordToken: 'old', JavaAccounts: [{ Id: 'a' }] }
  reset({ Edition: 'bedrock', DiscordToken: 'renewed', JavaAccounts: [{ Id: 'a' }, { Id: 'b' }] })
  const saver = new SettingsSaver(() => {}, assert.fail)
  await saver.save(diffSettings(window, { ...window, Edition: 'java' }))
  assert.deepEqual(backend.patches, [{ Edition: 'java' }])
  assert.deepEqual(backend.disk, { Edition: 'java', DiscordToken: 'renewed', JavaAccounts: [{ Id: 'a' }, { Id: 'b' }] })
})

test('equal lists and objects are not a change', () => {
  assert.deepEqual(diffSettings({ A: [1, { b: 2 }], C: 1 }, { A: [1, { b: 2 }], C: 2 }), { C: 2 })
})

test('dragging a slider writes a few times and ends on the last value', async () => {
  reset({ Blur: 0 })
  let last
  const saver = new SettingsSaver((merged) => (last = merged), assert.fail)
  const saves = []
  for (let i = 1; i <= 50; i++) saves.push(saver.save({ Blur: i }))
  assert.equal(saver.busy, true)
  await Promise.all(saves)
  assert.equal(backend.patches.length, 2)
  assert.equal(backend.disk.Blur, 50)
  assert.equal(last.Blur, 50)
  assert.equal(saver.busy, false)
})

test('a failed save is reported and does not stop the next one', async () => {
  reset({ A: 1, B: 1 })
  backend.failNext = true
  const failed = []
  const saver = new SettingsSaver(() => {}, (patch) => failed.push(patch))
  await Promise.all([saver.save({ A: 2 }), saver.save({ B: 2 })])
  assert.deepEqual(failed, [{ A: 2 }])
  assert.deepEqual(backend.disk, { A: 1, B: 2 })
})

test('undo restores only the keys that changed', () => {
  const before = { Accent: 'red', Token: 'old' }
  const undo = pickSettings(before, diffSettings(before, { ...before, Accent: 'blue' }))
  assert.deepEqual({ Accent: 'blue', Token: 'renewed', ...undo }, { Accent: 'red', Token: 'renewed' })
})
