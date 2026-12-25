// Translates the interface at build time. The screens keep plain English text;
// this step wraps it in lookups, with the English text itself as the key:
//
//   <b>Remove {name}?</b>   ->   <b>{__tx("Remove {name}?", { name: name })}</b>
//
// It covers text, the attributes in ATTRS, texts chosen by ?: and ||, toasts and
// confirmations. A text without a translation stays English. The catalogues are
// src/lib/i18n/<language>.json; scripts/i18n.mjs lists what they lack.
import { parse } from 'svelte/compiler'
import MagicString from 'magic-string'

const ATTRS = new Set([
  'title', 'subtitle', 'label', 'aria-label', 'placeholder', 'data-tooltip', 'tooltip', 'hint', 'sub', 'description',
  'text', 'lead', 'meta', 'confirmLabel', 'cancelLabel', 'actionLabel', 'emptyText', 'message', 'detail',
])
/** Properties of our own tables, shown with `{x.label}`. */
const PROPS = new Set(['label', 'hint', 'sub', 'detail', 'blurb', 'description', 'group'])
const CALLS = new Set(['onToast', 'toast', 'showToast', 'say', 'confirm', 'askConfirm', 'deferDelete'])
/** Our own tables: `LABELS[id]`. */
const TABLE = /^[A-Z][A-Z0-9_]+$/
/** Helpers that give a name give the user's words, not ours. */
const OWN_WORDS = /^(?!.*(name|title|t$)).*(label|text|hint|format|fmt|describe|status|state|ago|played|relative|when)/i
const SKIP = new Set(['script', 'style', 'code', 'pre', 'svg', 'kbd', 'textarea'])
/** Names stay as they are. */
const NAMES = new Set(
  `Glacier Bedrock Java Horizon Discord Minecraft Fabric Quilt Forge NeoForge Modrinth CurseForge Microsoft Xbox Windows
   GitHub YouTube Latite Flarial OderSo LeviLamina Lunar NoRisk Dawn Lost.in.the.Forest Glacier.Games Glacier.Launcher
   Glacier.Client Glacier.Productions Latite.Client Flarial.Client Lunar.Client NameMC MCPEDL Vanilla OptiFine Sodium Iris`
    .split(/\s+/).map((n) => n.replaceAll('.', ' ')),
)

/** `key:part`, `rgba(`, `width:4px;` */
const CODE = /^[\w-]+:\S|^\w+\((?!s\))|^:|;\s*$|;[\w-]+:/
const FONTS = new Set(['Arial', 'Cascadia Code', 'Comic Sans MS', 'Consolas', 'Georgia', 'Inter', 'JetBrains Mono', 'Roboto', 'Tahoma', 'Trebuchet MS', 'Verdana'])

const squash = (s) => s.replace(/\s+/g, ' ')

function wordy(text, loose = false) {
  const s = squash(text).trim()
  if (!/[a-z]{2}/.test(s) || NAMES.has(s)) return false
  if (/^(https?:|fa-|\.|#|--)/.test(s) || /^[\w-]+(\.[\w-]+)+$/.test(s)) return false
  // Component names, paths of pictures, keys and pieces of CSS.
  if (/^[A-Z][a-z]+[A-Z]\w*$/.test(s) || /^M ?-?[\d.]+[ ,\d.-]/.test(s) || CODE.test(s) || FONTS.has(s)) return false
  if (loose) return /[A-Za-z]{3}/.test(s)
  // A string in code: a sentence or a capitalised word, never a key or a class list.
  return /^[A-Z][a-z]/.test(s) || (/\s/.test(s) && /^[A-Z0-9]/.test(s))
}

/** Transforms one component. `seen` collects every key it uses. */
export function translate(source, filename = '', seen = new Set()) {
  const ast = parse(source, { modern: true, filename })
  const out = new MagicString(source)
  let used = false
  const compared = new Set()
  /** Objects of the component that only hold texts: `{ manual: 'You made it' }`. */
  const tables = new Set()
  const src = (n) => source.slice(n.start, n.end)

  function nameOf(e, taken) {
    let n = 'v'
    if (e.type === 'Identifier') n = e.name
    else if (e.type === 'MemberExpression' && e.property.type === 'Identifier' && !e.computed) {
      n = e.property.name
      if (n === 'length') n = 'count'
    } else if (e.type === 'CallExpression') {
      const c = e.callee
      n = c.type === 'Identifier' ? c.name : c.property?.name ?? 'v'
    }
    // An English plural ending, which a translation may leave out.
    const ends = e.type === 'ConditionalExpression' ? [e.consequent.value, e.alternate.value] : []
    if (ends.includes('') && ends.some((x) => x === 's' || x === 'es')) n = 's'
    n = n.replace(/\W/g, '') || 'v'
    let name = n
    for (let i = 2; taken.has(name); i++) name = n + i
    taken.add(name)
    return name
  }

  /** The code of a value inside a message, with the words it may choose between. */
  function value(e) {
    if (e.type === 'ConditionalExpression') return `(${src(e.test)} ? ${value(e.consequent)} : ${value(e.alternate)})`
    if (e.type === 'LogicalExpression') return `(${value(e.left)} ${e.operator} ${value(e.right)})`
    if (e.type === 'Literal' && typeof e.value === 'string' && wordy(e.value) && !compared.has(e.value)) return message([e.value])
    return `(${src(e)})`
  }

  /** `parts`: strings and expressions, as one message. */
  function message(parts) {
    const taken = new Set()
    const params = []
    let key = ''
    for (const p of parts) {
      if (typeof p === 'string') key += p
      else {
        const name = nameOf(p, taken)
        key += `{${name}}`
        params.push(`${JSON.stringify(name)}: ${value(p)}`)
      }
    }
    key = squash(key).trim()
    seen.add(key)
    used = true
    return `__tx(${JSON.stringify(key)}${params.length ? `, { ${params.join(', ')} }` : ''})`
  }

  /** Rewrites the places of an expression whose value is what gets shown. */
  function shown(e, inText = false) {
    if (!e) return
    if (e.type === 'TSAsExpression' || e.type === 'TSNonNullExpression') return shown(e.expression, inText)
    if (e.type === 'Literal' && typeof e.value === 'string') {
      if (wordy(e.value) && !compared.has(e.value)) out.overwrite(e.start, e.end, keepEdges(e.value, message([e.value])))
    } else if (e.type === 'TemplateLiteral') {
      const text = e.quasis.map((q) => q.value.cooked).join(' ')
      if (CODE.test(text.trim()) || (!/\s[A-Za-z]|^[A-Z][a-z]/.test(text)) || /^M ?\d/.test(text)) return
      if (!/[A-Za-z]{3}/.test(text) || !/[a-z]{2}/.test(text) || /^(https?:|fa-)/.test(text)) return
      const parts = []
      e.quasis.forEach((q, i) => {
        parts.push(q.value.cooked)
        if (e.expressions[i]) parts.push(e.expressions[i])
      })
      const whole = e.quasis[0].value.cooked + '\0' + e.quasis.at(-1).value.cooked
      out.overwrite(e.start, e.end, keepEdges(whole, message(parts)))
    } else if (e.type === 'ConditionalExpression') {
      shown(e.consequent, inText)
      shown(e.alternate, inText)
    } else if (e.type === 'LogicalExpression') {
      shown(e.left, inText)
      shown(e.right, inText)
    } else if (e.type === 'MemberExpression' && !e.computed && PROPS.has(e.property.name)) {
      lookup(e)
    } else if (e.type === 'MemberExpression' && e.computed && (TABLE.test(e.object.name ?? '') || tables.has(e.object.name))) {
      lookup(e)
    } else if (inText && e.type === 'Identifier' && PROPS.has(e.name)) {
      lookup(e)
    } else if (inText && e.type === 'CallExpression' && OWN_WORDS.test(COMPONENT(e.callee))) {
      // A helper that may answer with a word of ours, like "Never played".
      lookup(e)
    }
  }

  function lookup(e) {
    out.appendLeft(e.start, '__tv(').appendRight(e.end, ')')
    used = true
  }

  /** Spaces at the ends belong to the layout, not to the message. */
  function keepEdges(raw, code) {
    const a = /^\s/.test(raw) ? '" " + ' : ''
    const b = /\s$/.test(raw) ? ' + " "' : ''
    return a || b ? `(${a}${code}${b})` : code
  }

  function run(nodes) {
    const hasText = nodes.some((n) => n.type === 'Text' && wordy(n.data, true))
    if (!hasText) {
      for (const n of nodes) if (n.type === 'ExpressionTag') shown(n.expression, true)
      return
    }
    const text = (n) => n.data
    const first = nodes[0]
    const last = nodes.at(-1)
    const lead = first.type === 'Text' ? /^\s*/.exec(source.slice(first.start, first.end))[0] : ''
    const tail = last.type === 'Text' ? /\s*$/.exec(source.slice(last.start, last.end))[0] : ''
    const parts = nodes.map((n) => (n.type === 'Text' ? text(n) : n.expression))
    out.overwrite(first.start, last.end, `${lead}{${message(parts)}}${tail}`)
  }

  function children(nodes) {
    let group = []
    const flush = () => {
      if (group.length) run(group)
      group = []
    }
    for (const n of nodes) {
      if (n.type === 'Text' || n.type === 'ExpressionTag') group.push(n)
      else {
        flush()
        node(n)
      }
    }
    flush()
  }

  function attribute(a, component) {
    if (a.type !== 'Attribute' || a.value === true || !(ATTRS.has(a.name) || (component && a.name === 'name'))) return
    const value = Array.isArray(a.value) ? a.value : [a.value]
    if (value.length === 1 && value[0].type === 'ExpressionTag') return shown(value[0].expression, true)
    if (!value.some((v) => v.type === 'Text' && wordy(v.data, value.length > 1))) return
    const parts = value.map((v) => (v.type === 'Text' ? v.data : v.expression))
    out.overwrite(a.start, a.end, `${a.name}={${message(parts)}}`)
  }

  function node(n) {
    if (!n || typeof n !== 'object') return
    if (n.type === 'Fragment') return children(n.nodes)
    if (n.attributes) {
      if (SKIP.has(n.name)) return
      for (const a of n.attributes) attribute(a, n.type === 'Component')
      // The text of an option without a value is its value.
      if (n.name === 'option' && !n.attributes.some((a) => a.name === 'value')) return
    }
    for (const key of ['fragment', 'consequent', 'alternate', 'body', 'fallback', 'pending', 'then', 'catch']) {
      if (n[key]?.type === 'Fragment') node(n[key])
    }
  }

  const COMPONENT = (e) => (e.type === 'Identifier' ? e.name : e.type === 'MemberExpression' ? e.property.name : '')
  /** Toasts and confirmations, wherever the code calls them. */
  function calls(n, inScript) {
    if (!n || typeof n !== 'object') return
    if (Array.isArray(n)) return n.forEach((x) => calls(x, inScript))
    if (n.type === 'CallExpression' && CALLS.has(COMPONENT(n.callee)) && n.arguments[0]) {
      const a = n.arguments[0]
      if (a.type === 'ObjectExpression') {
        for (const p of a.properties) if (p.key?.name === 'label') shown(p.value)
      } else shown(a)
      for (const extra of n.arguments.slice(1)) calls(extra, inScript)
      return
    }
    if (inScript) {
      // What a function or a derived value answers with is what gets shown.
      if (n.type === 'ReturnStatement') shown(n.argument)
      else if (n.type === 'ArrowFunctionExpression' && n.body.type !== 'BlockStatement') shown(n.body)
      else if (n.type === 'CallExpression' && COMPONENT(n.callee) === '$derived') shown(n.arguments[0])
      if (n.type === 'VariableDeclarator' && (TABLE.test(n.id?.name ?? '') || tables.has(n.id?.name))) collect(n.init)
    }
    // Tables of labels: only collected here, translated where they are shown.
    if (inScript && n.type === 'Property' && PROPS.has(n.key?.name) && n.value?.type === 'Literal' && wordy(String(n.value.value)))
      seen.add(squash(n.value.value).trim())
    for (const k in n) if (k !== 'parent' && k !== 'loc' && typeof n[k] === 'object') calls(n[k], inScript)
  }

  /** Every text in one of our own tables. */
  function collect(n) {
    if (!n || typeof n !== 'object') return
    if (Array.isArray(n)) return n.forEach(collect)
    if (n.type === 'Property') return collect(n.value)
    if (n.type === 'Literal' && typeof n.value === 'string' && wordy(n.value) && !compared.has(n.value)) seen.add(squash(n.value).trim())
    for (const k in n) if (k !== 'parent' && k !== 'loc' && typeof n[k] === 'object') collect(n[k])
  }

  /** Strings the code compares with are keys, whatever they look like. Finds the tables of texts too. */
  function findCompared(n) {
    if (!n || typeof n !== 'object') return
    if (Array.isArray(n)) return n.forEach(findCompared)
    const values = n.type === 'VariableDeclarator' && n.init?.type === 'ObjectExpression' ? n.init.properties.map((x) => x.value) : []
    if (values.length > 1 && values.every((v) => v?.type === 'Literal' && typeof v.value === 'string' && wordy(v.value))) tables.add(n.id.name)
    const sides = n.type === 'BinaryExpression' && /^[!=]==?$/.test(n.operator) ? [n.left, n.right] : n.type === 'SwitchCase' ? [n.test] : []
    for (const x of sides) if (x?.type === 'Literal') compared.add(x.value)
    for (const k in n) if (k !== 'parent' && k !== 'loc' && typeof n[k] === 'object') findCompared(n[k])
  }

  findCompared(ast.fragment)
  if (ast.instance) findCompared(ast.instance.content)
  if (ast.module) findCompared(ast.module.content)
  node(ast.fragment)
  if (ast.instance) calls(ast.instance.content, true)
  if (ast.module) calls(ast.module.content, true)

  if (!used) return null
  const line = `import { tx as __tx, tv as __tv } from '/src/lib/i18nStore.svelte';`
  if (ast.instance) out.appendLeft(ast.instance.content.start, line)
  else out.prepend(`<script lang="ts">${line}</script>\n`)
  return { code: out.toString(), map: out.generateMap({ source: filename, hires: true }) }
}

/** A Svelte preprocessor; must run before the one that strips types. */
export const i18n = () => ({
  name: 'glacier-i18n',
  markup: ({ content, filename }) =>
    filename?.replaceAll('\\', '/').includes('/node_modules/') ? undefined : translate(content, filename) ?? undefined,
})
