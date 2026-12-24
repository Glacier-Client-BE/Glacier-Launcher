// Reachability check: can every screen be opened with visible buttons, in at most
// three clicks from Home, in each edition, and is there a way back?
//
//   1. WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS='--remote-debugging-port=9223' npm run dev
//   2. node scripts/reachability.mjs [WIDTHxHEIGHT] [edition ...]
//
// Search and the "All panels" list do not count as routes and are never clicked.
// Every backend call is intercepted: only read-only commands reach the app, so a
// click can never install, delete, launch, save or open anything.
//   Without the app: node scripts/reachability.mjs --static
// A screen listed as ok was really opened. On a slow PC a MISS can be a click that
// came too early, so repeat the run (TRACE=1 shows every click) before believing one.
// Exit code 0 = every screen reachable, 1 = something is not, 2 = could not run.

const SHARED = ['skinlibrary', 'profile', 'stats', 'logs', 'downloads', 'news', 'settings', 'credits', 'system-check']
/** The screens each edition must offer. A new view belongs in at least one list. */
const EXPECTED = {
  bedrock: [
    'clients', 'versions', 'clientlibrary', 'instances', 'bedrock-versions', 'bedrockworlds', 'leveldat', 'servers',
    'bedrockpacks', 'bedrock-addons', 'tweaks', 'levilamina-mods', 'pack-tools', 'bedrockbackups',
    'bedrockscreenshots', 'utilities', ...SHARED,
  ],
  java: [
    'java-instances', 'instance-detail', 'instance-wizard', 'import-launcher', 'mc-versions', 'java-mods', 'modpacks',
    'sync-packs', 'tweaks', 'pack-tools', 'launchers', 'java-backups', 'java-screenshots',
    'servers', ...SHARED,
  ],
  horizon: [
    'horizon', 'horizon-instances', 'horizon-mods', 'horizon-worlds', 'horizon-servers', 'horizon-launch', ...SHARED,
  ],
  // Minecraft's own tools (skins, accounts, system check) belong to the other editions.
  glacier: ['game', 'games-versions', 'games-mods', 'games-packs', 'games-saves', 'downloads', 'settings', 'credits'],
}

const READ_ONLY = /^(get|list|fetch|search|is|has|installed|read|ping|detect|check|peek|analyze|diff|preview|find)_|^(active_bedrock_instance_id|active_oderso_dll|bedrock_(auto_backup_interval|backups_dir|log_dirs|marketplace_reminder_dismissed|options_exist|options_has_backup|screenshots_dir|worlds_dir)|client_library_(site_url|versions)|client_support|console_snapshot|data_move_status|discord_(preview|status)|flarial_client_(installed|path)|glacier_installed_size_bytes|horizon_(content_folder|game_version|content_list|datapacks_list|get_launch_options|instances_list|native_status|registry_installed|registry_search|releases|server_console|servers_list|settings_get|status|tailscale_status|worlds)|image_thumb|java_instance_covers|java_prelaunch_check|latest_java_crash_report|latite_(client_path|version_(dll_path|installed))|launcher_(changelog|changelog_history|version)|levilamina_(client_installed|client_path|mod_statuses)|levilamina_version_status|load_config_profile|log_looks_like_crash|notification_unread_count|oderso_(client_installed|client_path|dll_installed)|pack_tools_textures?|path_exists|resolve_com_mojang_folder|resolve_mod_dependencies|shaders_unavailable_reason|storage_overview|theme_css_vars|theme_presets|tweaks_java_versions|vanilla_bedrock_version_installed)$/
const PLUGIN_OK = /^plugin:(event\|(listen|unlisten)|window\|(is_|inner_|outer_|scale_factor|current_monitor|title|theme)|app\|(version|name)|log\|log)/

const args = process.argv.slice(2)

// `--static` needs no running app (CI): every view must be in a list above, so
// nobody can add a screen without deciding how it is reached.
if (args.includes('--static')) {
  const { readFileSync } = await import('node:fs')
  const app = readFileSync(new URL('../frontend/src/App.svelte', import.meta.url), 'utf8')
  const union = /type View =([\s\S]*?)\r?\n\r?\n/.exec(app)?.[1] ?? ''
  const views = [...union.matchAll(/'([a-z0-9-]+)'/g)].map((m) => m[1]).filter((v) => v !== 'home')
  const listed = new Set(Object.values(EXPECTED).flat())
  const unlisted = views.filter((v) => !listed.has(v))
  const stale = [...listed].filter((v) => !views.includes(v))
  if (!views.length) console.error('Could not read the View type from App.svelte.')
  if (unlisted.length) console.error('Views missing from scripts/reachability.mjs: ' + unlisted.join(', '))
  if (stale.length) console.error('Listed views that no longer exist: ' + stale.join(', '))
  const ok = views.length > 0 && !unlisted.length && !stale.length
  if (ok) console.log(`${views.length} views, all listed.`)
  process.exit(ok ? 0 : 1)
}
const size = args.find((a) => /^\d+x\d+$/.test(a)) ?? '1280x800'
const editions = args.filter((a) => a in EXPECTED)
const [width, height] = size.split('x').map(Number)

let targets
try {
  targets = await (await fetch('http://127.0.0.1:9223/json/list')).json()
} catch {
  console.error('The dev app is not running with --remote-debugging-port=9223.')
  process.exit(2)
}
const page = targets.find((t) => t.type === 'page' && /^http:\/\/localhost:1420\/?(index\.html)?$/.test(t.url))
if (!page) {
  console.error('No launcher window found on port 9223.')
  process.exit(2)
}

const ws = new WebSocket(page.webSocketDebuggerUrl)
await new Promise((resolve) => (ws.onopen = resolve))
let nextId = 0
const waiting = new Map()
const blocked = new Map()
const exceptions = new Set()
const send = (method, params = {}) =>
  new Promise((resolve) => {
    const id = ++nextId
    waiting.set(id, resolve)
    ws.send(JSON.stringify({ id, method, params }))
  })
ws.onmessage = (event) => {
  const msg = JSON.parse(event.data)
  if (msg.id) {
    waiting.get(msg.id)?.(msg.result ?? msg)
    waiting.delete(msg.id)
  } else if (msg.method === 'Fetch.requestPaused') {
    const { requestId, request, responseStatusCode } = msg.params
    const cmd = decodeURIComponent(new URL(request.url).pathname.slice(1))
    if (responseStatusCode) {
      void keepEdition(requestId, msg.params)
    } else if (cmd === 'get_settings') {
      void send('Fetch.continueRequest', { requestId, interceptResponse: true })
    } else if (request.method !== 'POST' || READ_ONLY.test(cmd) || PLUGIN_OK.test(cmd)) {
      void send('Fetch.continueRequest', { requestId })
    } else {
      blocked.set(cmd, (blocked.get(cmd) ?? 0) + 1)
      void send('Fetch.fulfillRequest', {
        requestId,
        responseCode: 200,
        responseHeaders: [
          // Saves pretend to work; anything else fails cleanly, as the app
          // expects from a refused command (a bare null would confuse it).
          { name: 'Tauri-Response', value: cmd === 'patch_settings' ? 'ok' : 'error' },
          { name: 'Content-Type', value: 'application/json' },
          { name: 'Access-Control-Allow-Origin', value: '*' },
          { name: 'Access-Control-Expose-Headers', value: 'Tauri-Response' },
        ],
        body: Buffer.from(cmd === 'patch_settings' ? 'null' : '"blocked by the reachability check"').toString('base64'),
      })
    }
  } else if (msg.method === 'Runtime.exceptionThrown') {
    const d = msg.params.exceptionDetails
    exceptions.add((d.exception?.description ?? d.text).split('\n')[0].slice(0, 160))
  }
}
/** Saves are blocked, so the file still names the user's own edition. Whenever
 *  the app re-reads it, answer with the edition being checked instead. */
let currentEdition = ''
async function keepEdition(requestId, { responseStatusCode, responseHeaders }) {
  const { body, base64Encoded } = await send('Fetch.getResponseBody', { requestId })
  let settings = null
  try {
    settings = JSON.parse(base64Encoded ? Buffer.from(body, 'base64').toString('utf8') : body)
  } catch {
    // The window reloaded while the reply was on its way; pass it on untouched.
  }
  if (!settings || !currentEdition) return void send('Fetch.continueResponse', { requestId })
  settings.Edition = currentEdition
  await send('Fetch.fulfillRequest', {
    requestId,
    responseCode: responseStatusCode,
    responseHeaders: responseHeaders.filter((h) => h.name.toLowerCase() !== 'content-length'),
    body: Buffer.from(JSON.stringify(settings)).toString('base64'),
  })
}
// Tauri falls back to WebView2's own message channel when a request fails (every
// reload fails a few), and requests are all this script can block. So that
// channel is switched off before any page code runs, on every load.
const NO_FALLBACK = `(() => {
  const off = () => { window.__fallbackCalls = (window.__fallbackCalls ?? 0) + 1 }
  window.chrome.webview.postMessage = off
  window.__fallbackOff = () => window.chrome.webview.postMessage === off
})()`
const evaluate = async (expression) => {
  const r = await send('Runtime.evaluate', { expression, awaitPromise: true, returnByValue: true })
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text)
  return r.result?.value
}

// Helpers installed in the page. Each call does one thing and returns: Node
// drives every click, so if this script dies the clicking stops with it.
function install() {
  const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
  const text = (el) =>
    (el.getAttribute('aria-label') || el.innerText || el.getAttribute('data-tooltip') || el.title || '').replace(/\s+/g, ' ').trim()
  const onScreen = (el) => {
    if (!el.isConnected || el.disabled || !el.checkVisibility({ checkOpacity: true, checkVisibilityCSS: true })) return false
    // Inside a box that clips without scrolling, a person cannot bring it into view.
    for (let part = el, box = el.parentElement; box; box = box.parentElement) {
      const style = getComputedStyle(box)
      if (/auto|scroll/.test(style.overflowY + style.overflowX)) part = box
      else if (/hidden|clip/.test(style.overflowY)) {
        const inner = part.getBoundingClientRect()
        const outer = box.getBoundingClientRect()
        const middle = inner.top + inner.height / 2
        if (middle > outer.bottom || middle < outer.top) return false
      }
    }
    el.scrollIntoView({ block: 'nearest', inline: 'nearest' })
    const b = el.getBoundingClientRect()
    if (b.width < 4 || b.height < 4) return false
    const x = b.left + b.width / 2
    const y = b.top + b.height / 2
    if (x < 0 || y < 0 || x > innerWidth || y > innerHeight) return false
    const hit = document.elementFromPoint(x, y)
    return !!hit && (el.contains(hit) || hit.contains(el))
  }
  // Never routes, or not ours to press: search, window controls, edition tabs, actions.
  const SKIP =
    /^(search|all panels|minimi[sz]e|maximi[sz]e|restore|close|back|bedrock|java|horizon|copy|launch(?! options)|play|stop|cancel|clear|delete|remove|install|download|uninstall|sign (in|out)|log ?(in|out)|refresh|retry|got it|select|apply|save|reset|enable|disable|notifications|open (folder|log)|update)\b/i
  const key = (el) => el.tagName + '|' + [...el.classList].filter((c) => !/^(svelte-|active|on$|open$)/.test(c)).join('.') + '|' + text(el).slice(0, 60)
  const all = () => {
    const perClass = new Map()
    const out = new Map()
    for (const el of document.querySelectorAll('button, summary, [role=menuitem], [role=tab]')) {
      const label = text(el)
      if (!label || SKIP.test(label) || el.getAttribute('role') === 'switch' || el.classList.contains('toggle')) continue
      // Cards repeat the same "More actions" button; try the first few of each.
      const base = key(el)
      let k = base
      for (let n = 2; out.has(k) && n <= 5; n++) k = `${base}#${n}`
      if (out.has(k)) continue
      const cls = base.split('|')[1]
      // Rows of data share a class: eight samples show where that kind of row leads.
      if ((perClass.get(cls) ?? 0) >= 8 || !onScreen(el)) continue
      perClass.set(cls, (perClass.get(cls) ?? 0) + 1)
      out.set(k, el)
    }
    return out
  }
  window.__reach = {
    view: () => window.__glView(),
    list: () => [...all()].map(([k, el]) => ({ key: k, label: text(el).slice(0, 40) })),
    async open(view) {
      if (view === 'home') window.__glacierOpen('home')
      else window.__glOpen(view)
      for (let i = 0; i < 30; i++) {
        await sleep(60)
        const body = document.querySelector('.panel-body, .panel-overlay')
        if (window.__glView() === view && (view === 'home' || (body?.innerText.trim().length ?? 0) > 30)) break
      }
      await sleep(180)
    },
    async click(k) {
      const el = all().get(k)
      if (!el) return null
      const from = window.__glView()
      el.click()
      for (let i = 0; i < 8 && window.__glView() === from; i++) await sleep(40)
      return window.__glView()
    },
    /** Closes whatever is still covering the screen; true when something was. */
    dismiss() {
      const layer = [...document.querySelectorAll('.notif-backdrop, .lib-menu-backdrop, .nf-backdrop, .modal-overlay, .modal-backdrop')].filter((b) => b.checkVisibility())
      for (const b of layer) b.click()
      for (const d of document.querySelectorAll('details[open]')) d.open = false
      return layer.length > 0
    },
    async edition(name) {
      const art = { bedrock: 'mc-logo', java: 'mc-java-logo', horizon: 'horizon', glacier: 'images/icon' }[name]
      const tab = [...document.querySelectorAll('.edition-tab')].find((b) => b.querySelector('img')?.src.includes(art))
      if (!tab || !onScreen(tab)) return false
      tab.click()
      await sleep(900)
      return true
    },
    canLeave: () =>
      [...document.querySelectorAll('.panel-back-btn, .rail button')].some((b) => /back|home|close/i.test(text(b) + ' ' + b.className) && onScreen(b)),
  }
}

const trace = process.env.TRACE ? (...a) => console.log('   ', ...a) : () => {}

/** Reloads the window, which closes every menu and dialog the crawl opened. */
async function restart(edition) {
  await send('Page.reload')
  for (let i = 0; i < 60; i++) {
    await new Promise((r) => setTimeout(r, 200))
    if (await evaluate("typeof window.__glView === 'function' && !!document.querySelector('.edition-tab')").catch(() => false)) break
  }
  if (!(await evaluate('window.__fallbackOff?.() === true'))) throw new Error('Could not switch off the fallback channel, so clicks would not be safe.')
  await evaluate(`(${install.toString()})()`)
  await evaluate("window.__reach.open('home')")
  if (!(await evaluate(`window.__reach.edition(${JSON.stringify(edition)})`))) throw new Error('No visible edition tab for ' + edition)
}

async function crawl(edition, expected) {
  const call = (fn, ...a) => evaluate(`window.__reach.${fn}(${a.map((x) => JSON.stringify(x)).join(',')})`)
  currentEdition = edition
  await restart(edition)
  const found = { home: { clicks: 0, path: [] } }
  const pressed = new Set()
  const done = () => expected.every((v) => found[v])
  const note = (view, clicks, path, queue) => {
    if (!view || found[view]) return
    found[view] = { clicks, path }
    queue.push(view)
  }
  let level = ['home']
  for (let clicks = 1; clicks <= 3 && level.length && !done(); clicks++) {
    const next = []
    for (const from of level) {
      if (done()) break
      // These need an instance or world, which only the real click supplies.
      if (['instance-detail', 'leveldat'].includes(from)) continue
      await call('open', from)
      // On a slow PC a screen can open just after click() stopped looking, so
      // whatever is showing before the next click belongs to the previous one.
      let previous = null
      const creditLate = async () => {
        const now = await call('view')
        if (previous && now !== from) note(now, previous.clicks, previous.path, next)
        previous = null
        return now
      }
      for (const { key, label } of await call('list')) {
        if (pressed.has(key) || done()) continue
        pressed.add(key)
        if ((await creditLate()) !== from) await call('open', from)
        const before = new Set((await call('list')).map((c) => c.key))
        let landed = await call('click', key)
        if (landed === null) {
          // Covered by something an earlier click left open: start clean, once.
          await restart(edition)
          await call('open', from)
          for (let i = 0; landed === null && i < 10; i++) {
            landed = await call('click', key)
            if (landed === null) await new Promise((r) => setTimeout(r, 300))
          }
        }
        trace(from, '>', key, '=>', landed)
        const path = [...found[from].path, label]
        if (landed && landed !== from) {
          note(landed, clicks, path, next)
          continue
        }
        previous = { clicks, path }
        if (clicks === 3) continue
        // Opened just now? Then its buttons are a screen's, not a menu's.
        if ((await call('view')) !== from) continue
        // Still here: entries that just appeared belong to a menu and cost one more click.
        const menu = (await call('list')).filter((c) => !before.has(c.key) && !pressed.has(c.key)).slice(0, 14)
        for (const [n, entry] of menu.entries()) {
          pressed.add(entry.key)
          if (n > 0) {
            await creditLate()
            await call('open', from)
            // Some menus stay open across a visit elsewhere; pressing again would close them.
            if (!(await call('list')).some((c) => c.key === entry.key)) await call('click', key)
          }
          let to = await call('click', entry.key)
          if (to === null) {
            // The menu had closed, or its button was still busy or loading.
            // Start clean and keep trying for a few seconds.
            await restart(edition)
            await call('open', from)
            for (let i = 0; to === null && i < 10; i++) {
              if (!(await call('list')).some((c) => c.key === entry.key)) await call('click', key)
              await new Promise((r) => setTimeout(r, 400))
              to = await call('click', entry.key)
            }
          }
          trace(from, '>', label, '>', entry.key, '=>', to)
          if (to && to !== from) note(to, clicks + 1, [...path, entry.label], next)
          else {
            previous = { clicks: clicks + 1, path: [...path, entry.label] }
            await new Promise((r) => setTimeout(r, 150))
          }
        }
        if (menu.length) {
          await creditLate()
          await call('dismiss')
          await call('open', from)
          if ((await call('list')).some((c) => menu.some((m) => m.key === c.key))) await call('click', key)
        }
      }
      await creditLate()
    }
    level = next
  }
  const noBack = []
  for (const view of Object.keys(found)) {
    if (view === 'home') continue
    await call('open', view)
    if (!(await call('canLeave'))) noBack.push(view)
  }
  return { found, noBack }
}

await send('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false })
await send('Runtime.enable')
let failed = false
let storage = null
try {
  if ((await evaluate('typeof window.__glView')) !== 'function') throw new Error('window.__glView is missing: is this a dev build?')
  await send('Page.enable')
  await send('Page.addScriptToEvaluateOnNewDocument', { source: NO_FALLBACK })
  await send('Fetch.enable', { patterns: [{ urlPattern: '*ipc.localhost*' }] })
  exceptions.clear()
  // View modes and the picked Java client live in localStorage, which no IPC
  // block protects: remember it now and put it back at the end.
  storage = await evaluate('JSON.stringify({ ...localStorage })')
  await evaluate(`(${install.toString()})()`)
  for (const edition of editions.length ? editions : Object.keys(EXPECTED)) {
    const started = Date.now()
    const { found, noBack } = await crawl(edition, EXPECTED[edition])
    const missing = EXPECTED[edition].filter((v) => !found[v])
    console.log(`\n${edition} at ${size}: ${EXPECTED[edition].length - missing.length}/${EXPECTED[edition].length} screens reachable (${Math.round((Date.now() - started) / 1000)}s)`)
    for (const v of EXPECTED[edition]) if (found[v]) console.log(`  ok   ${v.padEnd(20)} ${found[v].clicks}  ${found[v].path.join(' > ')}`)
    for (const v of missing) console.log(`  MISS ${v}`)
    for (const v of noBack) console.log(`  NO WAY BACK ${v}`)
    if (missing.length || noBack.length) failed = true
  }
} catch (e) {
  console.error(String(e))
  process.exitCode = 2
} finally {
  if (storage) await evaluate(`(() => { localStorage.clear(); for (const [k, v] of Object.entries(${storage})) localStorage.setItem(k, v) })()`).catch(() => {})
  // Reload so nothing the crawl changed in memory can be saved afterwards.
  await send('Page.reload')
  await send('Fetch.disable')
  await send('Emulation.clearDeviceMetricsOverride')
  ws.close()
}
if (exceptions.size) console.log('\nerrors thrown in the page:\n  ' + [...exceptions].join('\n  '))
if (blocked.size) console.log('\nblocked writes: ' + [...blocked].map(([c, n]) => `${c}×${n}`).join(', '))
if (process.exitCode !== 2) process.exitCode = failed ? 1 : 0
