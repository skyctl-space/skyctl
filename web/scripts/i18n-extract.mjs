#!/usr/bin/env node
// Finds the text in web/src that still is not a translation key, and (with --write) rewrites it to t('key', {params}) / rich('key', {params}).
//
//   node web/scripts/i18n-extract.mjs            list what remains, per file (a count) and the first lines
//   node web/scripts/i18n-extract.mjs --list     every remaining literal, one per line
//   node web/scripts/i18n-extract.mjs --write    convert what can be converted safely and add the English to src/i18n/en.json
//
// What it converts: JSX text (a run of text, simple {expressions} and inline <b>/<code>/<em>/<i>/<strong>/<kbd> becomes ONE sentence with
// named parameters), string attributes that are shown (title, aria-label, placeholder, label, hint, ...), string and template literals in
// the branches of a {condition ? 'a' : 'b'}, and the same properties in object literals inside functions. What it leaves for a hand: text
// beside a button, a link or a component, plurals ({n === 1 ? '' : 's'}), and literals at module level (they would freeze the language).
import ts from 'typescript'
import fs from 'node:fs'
import path from 'node:path'
import { fileURLToPath } from 'node:url'

const here = path.dirname(fileURLToPath(import.meta.url))
const SRC = path.join(here, '..', 'src')
const EN = path.join(SRC, 'i18n', 'en.json')
const write = process.argv.includes('--write')
const listAll = process.argv.includes('--list')
const audit = process.argv.includes('--audit')
const broad = process.argv.includes('--broad') // also every sentence-like literal inside a function, wherever it stands

const ATTRS = new Set(['title', 'aria-label', 'placeholder', 'alt', 'label', 'hint', 'summary', 'off', 'why', 'detail', 'caption', 'heading', 'description', 'reason', 'tooltip', 'tip', 'aria-description', 'emptyText', 'help', 'note'])
const PROPS = new Set(['label', 'title', 'hint', 'summary', 'detail', 'text', 'reason', 'off', 'why', 'placeholder', 'description', 'caption', 'heading', 'note', 'help', 'tip', 'tooltip', 'message', 'what'])
const CALLS = { reportError: 1, setErr: 0, setError: 0, setMsg: 0, setNote: 0, setHint: 0, confirm: 0, alert: 0, prompt: 0 }
const INLINE = new Set(['b', 'strong', 'i', 'em', 'code', 'kbd'])
const SKIP_PARENT = new Set(['code', 'pre', 'style', 'script'])
const UNITS = new Set(['MB', 'GB', 'kB', 'KB', 'TB', 'px', 'ms', 's', 'min', 'h', 'fps', 'K', 'ADU', 'µs', 'Hz', 'MHz', 'V', 'W', 'A', 'mm', 'm', 'x', 'e-', 'dB', 'USB', 'RAM', 'FPS', 'UTC', 'ISO', 'SER', 'FITS', 'AM3', 'PNG', 'JPEG', 'RGB', 'LRGB', 'IP', 'URL'])
const hasLetters = (s) => /[A-Za-zÀ-ÿ]{2,}|[A-Za-z]{1}[a-z]/.test(s.replace(/\{\w+\}/g, '')) || /\b(OK|On|Go|No|Up)\b/.test(s)
const ident = (s) => /^[a-z0-9_.:/-]+$/.test(s) // an id, a path, a class: not a sentence

function listFiles(dir) {
  const out = []
  for (const f of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, f.name)
    if (f.isDirectory()) { if (f.name !== 'i18n' && f.name !== 'content') out.push(...listFiles(p)) } else if (/\.tsx?$/.test(f.name) && !f.name.endsWith('.d.ts')) out.push(p)
  }
  return out
}

const en = fs.existsSync(EN) ? JSON.parse(fs.readFileSync(EN, 'utf8')) : {}
const byText = new Map() // `${scope}|${text}` -> key
for (const [k, v] of Object.entries(en)) byText.set(`${k.split('.')[0]}|${v}`, k)

function slug(text) {
  const words = text.replace(/\{(\w+)\}/g, ' $1 ').replace(/<[^>]+>/g, ' ').toLowerCase().replace(/[^a-z0-9]+/g, ' ').trim().split(' ').filter(Boolean)
  return words.slice(0, 5).join('_') || 'text'
}
function keyFor(scope, text) {
  const known = byText.get(`${scope}|${text}`)
  if (known) return known
  const base = `${scope}.${slug(text)}`
  let k = base, i = 2
  while (k in en && en[k] !== text) k = `${base}_${i++}`
  en[k] = text
  byText.set(`${scope}|${text}`, k)
  return k
}

/** JSX's own whitespace rule for one text node. */
function cleanJsx(raw) {
  const lines = raw.split(/\r\n|\n|\r/)
  let last = 0
  lines.forEach((l, i) => { if (/[^ \t]/.test(l)) last = i })
  let out = ''
  lines.forEach((l, i) => {
    let s = l.replace(/\t/g, ' ')
    if (i !== 0) s = s.replace(/^[ ]+/, '')
    if (i !== lines.length - 1) s = s.replace(/[ ]+$/, '')
    if (s) { out += s; if (i !== last) out += ' ' }
  })
  return out
}
const decode = (s) => s.replace(/&middot;/g, '·').replace(/&nbsp;/g, ' ').replace(/&amp;/g, '&').replace(/&lt;/g, '<').replace(/&gt;/g, '>').replace(/&quot;/g, '"').replace(/&apos;/g, "'").replace(/&times;/g, '×').replace(/&hellip;/g, '…').replace(/&ndash;/g, '–').replace(/&mdash;/g, '—').replace(/&deg;/g, '°').replace(/&#(\d+);/g, (_, n) => String.fromCharCode(+n))

let total = { converted: 0, remaining: 0 }
let audited = 0
const remainingLines = []
const perFile = new Map()

for (const file of listFiles(SRC)) {
  const rel = path.relative(SRC, file)
  const text = fs.readFileSync(file, 'utf8')
  const sf = ts.createSourceFile(file, text, ts.ScriptTarget.ES2020, true, file.endsWith('x') ? ts.ScriptKind.TSX : ts.ScriptKind.TS)
  const scope = path.basename(file).replace(/\.tsx?$/, '').toLowerCase()
  const edits = []
  let converted = 0, remaining = 0
  let needT = false, needRich = false
  // does the file use `t` as its own name (App.tsx: const t = status.tracking)?
  let shadow = false
  const visitShadow = (n) => {
    if ((ts.isVariableDeclaration(n) || ts.isParameter(n) || ts.isBindingElement(n)) && ts.isIdentifier(n.name) && n.name.text === 't') shadow = true
    ts.forEachChild(n, visitShadow)
  }
  visitShadow(sf)
  const T = shadow ? 'tx' : 't'
  const lineOf = (n) => sf.getLineAndCharacterOfPosition(n.getStart()).line + 1
  const flag = (n, what) => { remaining++; remainingLines.push(`${rel}:${lineOf(n)}  ${what.replace(/\s+/g, ' ').slice(0, 110)}`) }
  const inFunction = (n) => { for (let p = n.parent; p; p = p.parent) if (ts.isFunctionLike(p)) return true; return false }

  // a name for a parameter from its expression
  const used = new Set()
  const baseName = (e) => {
    let x = e
    while (ts.isNonNullExpression(x) || ts.isParenthesizedExpression(x) || ts.isAsExpression(x)) x = x.expression
    let name = 'value'
    if (ts.isIdentifier(x)) name = x.text
    else if (ts.isPropertyAccessExpression(x)) name = x.name.text
    else if (ts.isCallExpression(x)) {
      const c = x.expression
      if (ts.isPropertyAccessExpression(c)) {
        const obj = c.expression.getText()
        if (/^(Math|Number|String)$/.test(obj) && x.arguments[0]) name = baseName(x.arguments[0])
        else name = baseName(c.expression)
      } else if (/^(t|tx)$/.test(c.getText()) && x.arguments[0] && ts.isStringLiteral(x.arguments[0])) name = x.arguments[0].text.split('.').pop().split('_')[0]
      else if (x.arguments[0]) name = baseName(x.arguments[0])
    } else if (ts.isConditionalExpression(x)) name = baseName(x.condition)
    else if (ts.isBinaryExpression(x)) name = baseName(x.left)
    else if (ts.isElementAccessExpression(x)) name = baseName(x.expression)
    name = name.replace(/[^A-Za-z0-9_]/g, '') || 'value'
    if (/^\d/.test(name)) name = 'value'
    return ({ e: 'error', n: 'number', i: 'number', x: 'value', v: 'value', m: 'value', s: 'seconds', t: 'value' })[name] ?? name
  }
  const nameOf = (e) => {
    const name = baseName(e)
    let n = name, i = 2
    while (used.has(n)) n = `${name}${i++}`
    used.add(n)
    return n
  }
  const simple = (e) => {
    let ok = true
    const walk = (n) => {
      const parentCompare = n.parent && ts.isBinaryExpression(n.parent) && /^(===|!==|==|!=)$/.test(n.parent.operatorToken.getText())
      if ((ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) && !parentCompare && hasLetters(n.text) && !(ts.isCallExpression(n.parent) && /^(t|tx|rich)$/.test(n.parent.expression.getText()))) ok = false
      if (ts.isTemplateExpression(n) || ts.isJsxElement(n) || ts.isJsxSelfClosingElement(n) || ts.isJsxFragment(n) || ts.isArrowFunction(n) || ts.isFunctionExpression(n) || ts.isObjectLiteralExpression(n)) ok = false
      if (ts.isBinaryExpression(n) && /^(===|!==|==|!=|>|>=)$/.test(n.operatorToken.getText()) && ts.isNumericLiteral(n.right) && /^[01]$/.test(n.right.text) && n.parent && ts.isConditionalExpression(n.parent) && n.parent.condition === n) ok = false // a plural test
      if (ok) ts.forEachChild(n, walk)
    }
    walk(e)
    return ok && e.getText().length < 140
  }

  const call = (key, params, isRich) => {
    if (isRich) needRich = true; else needT = true
    const fn = isRich ? 'rich' : T
    const ps = params.length ? `, { ${params.map(([n, src]) => (n === src ? n : `${n}: ${src}`)).join(', ')} }` : ''
    return `${fn}('${key}'${ps})`
  }

  const finish = (str) => str.replace(/'/g, "\\'")
  void finish

  /** Turns a template literal (or plain string) into [message, params], or null when a substitution is not simple. */
  const fromTemplate = (n) => {
    used.clear()
    if (ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) return [n.text, []]
    if (!ts.isTemplateExpression(n)) return null
    let msg = n.head.text
    const params = []
    for (const sp of n.templateSpans) {
      if (!simple(sp.expression)) return null
      const nm = nameOf(sp.expression)
      params.push([nm, sp.expression.getText()])
      msg += `{${nm}}` + sp.literal.text
    }
    return [msg, params]
  }

  const convertString = (n, tag) => {
    const r = fromTemplate(n)
    if (!r || !hasLetters(r[0]) || ident(r[0])) return false
    if (UNITS.has(r[0].trim())) return false
    const key = keyFor(scope, r[0])
    const code = call(key, r[1], false)
    edits.push([n.getStart(), n.getEnd(), ts.isJsxAttribute(n.parent) ? `{${code}}` : code, tag])
    converted++
    return true
  }

  /** The string leaves of an expression in a display position. */
  const leaves = (e, out = []) => {
    if (ts.isParenthesizedExpression(e) || ts.isAsExpression(e) || ts.isNonNullExpression(e)) return leaves(e.expression, out)
    if (ts.isConditionalExpression(e)) { leaves(e.whenTrue, out); leaves(e.whenFalse, out); return out }
    if (ts.isBinaryExpression(e)) {
      const k = e.operatorToken.kind
      if (k === ts.SyntaxKind.AmpersandAmpersandToken) { leaves(e.right, out); return out }
      if (k === ts.SyntaxKind.BarBarToken || k === ts.SyntaxKind.QuestionQuestionToken) { leaves(e.left, out); leaves(e.right, out); return out }
      if (k === ts.SyntaxKind.PlusToken) return out
    }
    if (ts.isStringLiteral(e) || ts.isNoSubstitutionTemplateLiteral(e) || ts.isTemplateExpression(e)) out.push(e)
    return out
  }

  const displayExpr = (e) => {
    for (const l of leaves(e)) {
      if (ts.isTemplateExpression(l) || ts.isStringLiteral(l) || ts.isNoSubstitutionTemplateLiteral(l)) {
        if (l.pos < 0) continue
        const asStr = fromTemplate(l)
        if (!asStr) { if (hasLetters(l.getText())) flag(l, l.getText()); continue }
        if (!hasLetters(asStr[0]) || ident(asStr[0]) || UNITS.has(asStr[0].trim())) continue
        if (l.getText().length < 2) continue
        if (!inFunction(l)) { flag(l, `(module level) ${l.getText()}`); continue }
        if (write) convertString(l, 'expr'); else flag(l, l.getText())
      }
    }
  }

  /** Converts a run of children (text, simple expressions, inline elements) into one sentence. */
  const runOf = (children, parent) => {
    const nodes = []
    let ok = true
    let msg = ''
    const params = []
    let hasInline = false
    const piece = (c) => {
      if (ts.isJsxText(c)) { msg += decode(cleanJsx(c.text)); return true }
      if (ts.isJsxExpression(c) && c.expression && simple(c.expression)) {
        if (ts.isStringLiteral(c.expression) || ts.isNumericLiteral(c.expression)) return false
        const nm = nameOf(c.expression)
        params.push([nm, c.expression.getText()])
        msg += `{${nm}}`
        return true
      }
      if (ts.isJsxExpression(c) && c.expression && (ts.isStringLiteral(c.expression) && c.expression.text === ' ')) { msg += ' '; return true }
      if (ts.isJsxElement(c) && INLINE.has(c.openingElement.tagName.getText()) && c.openingElement.attributes.properties.length === 0) {
        const tag = c.openingElement.tagName.getText()
        const sub = runOf(c.children, c)
        if (!sub || sub.hasNested) return false
        hasInline = true
        for (const p of sub.params) { const i = params.findIndex((q) => q[0] === p[0]); if (i < 0) params.push(p) }
        msg += `<${tag}>${sub.msg}</${tag}>`
        return true
      }
      return false
    }
    for (const c of children) {
      if (ts.isJsxText(c) && !/[^\s]/.test(c.text) && !/^[^\n]+$/.test(c.text)) { nodes.push(c); piece(c); continue }
      if (!piece(c)) return null
      nodes.push(c)
    }
    return { nodes, msg, params, hasInline, hasNested: false, ok }
  }

  const visitChildren = (el, tagName) => {
    const kids = el.children
    // split into runs separated by "breaking" children (components, buttons, complex expressions)
    let i = 0
    while (i < kids.length) {
      const c = kids[i]
      // find the longest run starting at i that converts
      let j = kids.length
      let run = null
      while (j > i) {
        const slice = kids.slice(i, j)
        used.clear()
        run = runOf(slice, el)
        if (run && hasLetters(run.msg.replace(/<[^>]+>/g, '')) && run.msg.trim()) break
        run = null
        j--
      }
      if (run && !SKIP_PARENT.has(tagName)) {
        let m = run.msg
        const lead = /^\s/.test(m) ? ' ' : ''
        const trail = /\s$/.test(m) && m.trim() ? ' ' : ''
        m = m.replace(/\s+/g, ' ').trim()
        if (!hasLetters(m) || UNITS.has(m) || (/^\{\w+\}$/.test(m))) { i = j; continue }
        const first = run.nodes[0], last = run.nodes[run.nodes.length - 1]
        // a run with only a parameter and punctuation is left alone
        if (write) {
          const key = keyFor(scope, m)
          const call_ = call(key, run.params, run.hasInline || /<\/?(b|i|em|strong|code|kbd)>|\*[^*]+\*/.test(m))
          const out = `${lead ? "{' '}" : ''}{${call_}}${trail ? "{' '}" : ''}`
          edits.push([ts.isJsxText(first) ? first.pos : first.getStart(), last.getEnd(), out, 'run']) // a JsxText's own start includes the space before its words
          converted++
        } else { flag(first, m) }
        i = j
        continue
      }
      // children that break a run: look inside for display strings in expressions and nested elements
      if (ts.isJsxExpression(c) && c.expression) displayExpr(c.expression)
      else if (ts.isJsxText(c)) {
        const s = decode(cleanJsx(c.text))
        if (hasLetters(s) && !SKIP_PARENT.has(tagName)) flag(c, s)
      }
      i++
    }
  }

  const SKIP_ATTR = /^(className|id|key|type|role|data-.*|href|src|style|htmlFor|name|viewBox|d|fill|stroke|inputMode|autoComplete|rel|target|width|height|transform|points|cx|cy|r|x|y|tabIndex|aria-live|aria-haspopup|aria-controls|aria-describedby|aria-labelledby|aria-current|aria-sort|accept|pattern|method|min|max|step|lang|mode|variant|tone|size|kind|dir)$/
  const auditNode = (n) => {
    const isStr = ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n) || ts.isTemplateExpression(n)
    if (!isStr) return
    const txt = ts.isTemplateExpression(n) ? n.head.text + n.templateSpans.map((s) => '{}' + s.literal.text).join('') : n.text
    if (!/[A-Za-z]{2}/.test(txt) || ident(txt) || UNITS.has(txt.trim())) return
    if (!(/\s/.test(txt.trim()) || /^[A-Z][a-z]{3,}/.test(txt))) return
    const p = n.parent
    if (ts.isImportDeclaration(p) || ts.isExportDeclaration(p) || ts.isLiteralTypeNode(p) || ts.isCaseClause(p) || ts.isPropertyAccessExpression(p) || ts.isElementAccessExpression(p)) return
    if (ts.isJsxAttribute(p) && SKIP_ATTR.test(p.name.getText())) return
    if (ts.isBinaryExpression(p) && /[=!]==?|\bin\b/.test(p.operatorToken.getText())) return
    if (ts.isCallExpression(p) && /^(console\.|api$|fetch$|sessionStorage\.|localStorage\.|getSetting$|useSetting$|setAttribute$|querySelector|addEventListener|removeEventListener|dispatchEvent|CustomEvent|require$|test$|has$|includes$)/.test(p.expression.getText().replace(/\(.*/, ''))) return
    if (ts.isPropertyAssignment(p) && ts.isIdentifier(p.name) && /^(id|key|type|kind|go|mode|cls|className|tour|path|selector|api|route|icon|tone|testid|name|sig|driver|unit|fmt|href|url)$/.test(p.name.text)) return
    if (ts.isCallExpression(p) && /^(t|tx|rich)$/.test(p.expression.getText())) return
    if (write && broad && inFunction(n) && convertString(n, 'broad')) return
    // a module-level `name: 'text'` becomes a getter, so the text is read when it is used (not frozen when the page loads)
    if (write && broad && !inFunction(n) && ts.isPropertyAssignment(p) && p.initializer === n && ts.isIdentifier(p.name) && (ts.isStringLiteral(n) || ts.isNoSubstitutionTemplateLiteral(n)) && hasLetters(n.text)) {
      const key = keyFor(scope, n.text)
      needT = true
      edits.push([p.getStart(), p.getEnd(), `get ${p.name.text}() { return ${T}('${key}') }`, 'getter'])
      converted++
      return
    }
    const line = sf.getLineAndCharacterOfPosition(n.getStart()).line + 1
    const el = ts.isTemplateExpression(n) ? n.head.text + '${..}' : n.text
    remainingLines.push(`${rel}:${line}  ${el.replace(/\s+/g, ' ').slice(0, 100)}`)
    audited++
  }
  const visit = (n) => {
    if (audit || (write && broad)) auditNode(n)
    if (ts.isJsxElement(n)) {
      visitChildren(n, n.openingElement.tagName.getText())
    } else if (ts.isJsxFragment(n)) {
      visitChildren(n, '')
    }
    if (ts.isJsxAttribute(n) && n.initializer && ATTRS.has(n.name.getText())) {
      const init = n.initializer
      if (ts.isStringLiteral(init)) {
        const s = init.text
        if (hasLetters(s) && !ident(s) && !UNITS.has(s.trim())) {
          if (write) { const key = keyFor(scope, decode(s)); edits.push([init.getStart(), init.getEnd(), `{${call(key, [], false)}}`, 'attr']); converted++ } else flag(init, s)
        }
      } else if (ts.isJsxExpression(init) && init.expression) displayExpr(init.expression)
    }
    if (ts.isPropertyAssignment(n) && n.name && ts.isIdentifier(n.name) && PROPS.has(n.name.text) && !ts.isJsxAttribute(n.parent)) {
      const v = n.initializer
      if (v) displayExpr(v)
    }
    if (ts.isCallExpression(n) && ts.isIdentifier(n.expression) && n.expression.text in CALLS) {
      const a = n.arguments[CALLS[n.expression.text]]
      if (a) displayExpr(a)
    }
    if (ts.isNewExpression(n) && n.expression.getText() === 'Error' && n.arguments?.[0]) displayExpr(n.arguments[0])
    ts.forEachChild(n, visit)
  }
  visit(sf)

  if (write && edits.length) {
    // drop edits nested inside another (a run wins over what is inside it)
    edits.sort((a, b) => a[0] - b[0] || b[1] - a[1])
    const kept = []
    for (const e of edits) { if (kept.length && e[0] < kept[kept.length - 1][1]) continue; kept.push(e) }
    let out = text
    for (const [s, e, rep, kind] of kept.reverse()) {
      // a string in an attribute becomes {t()}; elsewhere the call replaces the literal
      out = out.slice(0, s) + rep + out.slice(e)
      void kind
    }
    // the import
    const depth = rel.split(path.sep).length - 1
    const from = depth === 0 ? './i18n' : '../'.repeat(depth) + 'i18n'
    const names = []
    if (needT) names.push(shadow ? 't as tx' : 't')
    if (needRich) names.push('rich')
    const re = new RegExp(`import \\{([^}]*)\\} from '${from.replace(/[./]/g, (c) => '\\' + c)}'`)
    const have = out.match(re)
    if (have) {
      const set = new Set(have[1].split(',').map((x) => x.trim()).filter(Boolean))
      names.forEach((x) => set.add(x))
      out = out.replace(re, `import { ${[...set].join(', ')} } from '${from}'`)
    } else {
      const imports = [...sf.statements].filter(ts.isImportDeclaration)
      const lastImp = imports[imports.length - 1]
      const at = lastImp ? lastImp.getEnd() : 0
      // positions moved: find the end of the last import in the new text
      const m = [...out.matchAll(/^import [^\n]*\n/gm)]
      const pos = m.length ? m[m.length - 1].index + m[m.length - 1][0].length : 0
      void at
      out = out.slice(0, pos) + `import { ${names.join(', ')} } from '${from}'\n` + out.slice(pos)
    }
    fs.writeFileSync(file, out)
  }
  total.converted += converted
  total.remaining += remaining
  if (converted || remaining) perFile.set(rel, { converted, remaining })
}

if (write) {
  const sorted = Object.fromEntries(Object.entries(en).sort(([a], [b]) => (a < b ? -1 : a > b ? 1 : 0)))
  fs.writeFileSync(EN, JSON.stringify(sorted, null, 2) + '\n')
}
if (audit) { console.log(remainingLines.join('\n')); console.log(`audit: ${audited} sentence-like literals not yet keys`) } else if (listAll) console.log(remainingLines.join('\n'))
else {
  for (const [f, c] of [...perFile].sort((a, b) => b[1].remaining - a[1].remaining)) console.log(`${String(c.remaining).padStart(4)} remaining  ${String(c.converted).padStart(4)} converted  ${f}`)
}
console.log(`${write ? 'converted' : 'would convert'}: ${total.converted}; remaining for a hand: ${total.remaining}`)
