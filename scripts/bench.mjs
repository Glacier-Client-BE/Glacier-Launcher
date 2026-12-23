// Where does the time go? Times read-only backend commands and how long screens
// take to open, in the running app (dev or release build):
//
//   WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9223' <start the app>
//   node scripts/bench.mjs [label]
//
// Measure a release build before blaming the PC: the dev build has all
// optimisation switched off.

const label = process.argv[2] ?? 'run'
const targets = await (await fetch('http://127.0.0.1:9223/json/list')).json().catch(() => [])
const page = targets.find((t) => t.type === 'page' && !/console/.test(t.url))
if (!page) {
  console.error('No launcher window on port 9223.')
  process.exit(2)
}
const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((r) => (ws.onopen = r))
let id = 0
const waiting = new Map()
ws.onmessage = (m) => {
  const d = JSON.parse(m.data)
  waiting.get(d.id)?.(d.result ?? d)
  waiting.delete(d.id)
}
const send = (method, params = {}) => new Promise((r) => (waiting.set(++id, r), ws.send(JSON.stringify({ id, method, params }))))
const evaluate = async (fn, ...args) => {
  const r = await send('Runtime.evaluate', { expression: `(${fn})(${args.map((a) => JSON.stringify(a)).join(',')})`, awaitPromise: true, returnByValue: true })
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text)
  return r.result.value
}

const COMMANDS = [
  ['launcher_version'], // the cost of a call that does nothing
  ['get_settings'],
  ['installed_bedrock_version'],
  ['is_bedrock_game_running'],
  ['list_bedrock_worlds', { instanceDir: '' }],
  ['list_bedrock_packs', { instanceDir: '', kind: 'resource' }],
  ['list_bedrock_screenshots', { instanceDir: '' }],
  ['list_bedrock_instances'],
  ['list_java_instances'],
  ['list_saved_skins'],
  ['list_themes'],
  ['get_stats_summary', { days: 14, recentCount: 20 }],
  ['horizon_status'],
  ['horizon_instances_list'],
  ['get_system_snapshot'],
  ['run_system_doctor'],
]

const timings = await evaluate(async (commands) => {
  const { invoke } = window.__TAURI_INTERNALS__
  const out = []
  for (const [cmd, args] of commands) {
    const runs = []
    let error = ''
    for (let i = 0; i < 4; i++) {
      const t = performance.now()
      try {
        await invoke(cmd, args)
      } catch (e) {
        error = String(e).slice(0, 60)
      }
      runs.push(performance.now() - t)
      if (runs[0] > 3000) break
    }
    out.push({ cmd, first: runs[0], best: Math.min(...runs), error })
  }
  return out
}, COMMANDS)

const screens = await evaluate(async () => {
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
  const rail = () => [...document.querySelectorAll('.rail-item')]
  const paint = () => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(r)))
  const out = []
  for (let round = 0; round < 2; round++) {
    for (let i = 1; i < rail().length; i++) {
      rail()[0].click()
      await sleep(500)
      const long = []
      const observer = new PerformanceObserver((l) => long.push(...l.getEntries().map((e) => e.duration)))
      observer.observe({ type: 'longtask' })
      const t = performance.now()
      rail()[i].click()
      let shell = 0
      for (let n = 0; n < 300; n++) {
        await paint()
        const body = document.querySelector('.panel-body, .panel-overlay')
        if (body && !shell) shell = performance.now() - t
        if ((body?.innerText.trim().length ?? 0) > 30 && !body.querySelector('.skeleton-block, .is-skeleton')) break
      }
      const ready = performance.now() - t
      await sleep(300)
      observer.disconnect()
      out.push({ name: rail()[i].getAttribute('aria-label') + (round ? ' (again)' : ''), shell, ready, blocked: long.reduce((a, b) => a + b, 0) })
    }
  }
  rail()[0].click()
  await sleep(600)
  let frames = 0
  const end = performance.now() + 2000
  while (performance.now() < end) {
    await new Promise(requestAnimationFrame)
    frames++
  }
  return { out, fps: frames / 2, domReady: performance.getEntriesByType('navigation')[0]?.domContentLoadedEventEnd ?? 0 }
})

const ms = (n) => `${Math.round(n)}`.padStart(6)
console.log(`\n== ${label}: backend commands (ms)\n  first   best`)
for (const t of timings.sort((a, b) => b.best - a.best)) console.log(`${ms(t.first)} ${ms(t.best)}  ${t.cmd}${t.error ? '   ! ' + t.error : ''}`)
console.log(`\n== ${label}: opening a screen from Home (ms)\n  shell  ready  blocked`)
for (const s of screens.out) console.log(`${ms(s.shell)} ${ms(s.ready)} ${ms(s.blocked)}   ${s.name}`)
console.log(`\npage ready after ${Math.round(screens.domReady)} ms, Home draws ${Math.round(screens.fps)} frames a second when idle`)
ws.close()
