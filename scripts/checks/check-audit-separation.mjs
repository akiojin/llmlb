#!/usr/bin/env node
// check-audit-separation.mjs - 監査専用データの用途分離の検査
// （AUD-001 FR-012・AC-012 / Issue #1031）
//
// 操作者・発行者・利用者・変更対象の対応は監査記録に無期限で残る。使用履歴・出力・集計が
// それを読むと、期限のある利用記録が無期限の個人の記録になるため、監査と完全性検証だけに読出しを許す。
// 監査専用の表・型と許可された参照元は audit-separation.json で版管理する。
//
// 失敗にするもの:
//   - 許可されていないファイルからの、監査専用の表・型への参照
//   - 書込みだけを許可したファイルでの、INSERT 以外の参照
//   - 監査を読む関数の、許可されていないファイルからの呼出し（何段の間接呼出しでも）
//   - 監査専用の表を読むビューと、他の表のトリガー
//   - 参照先の表を読み取れない SQL（分割した表名、差し込んだ表名、未確認の実行時組立て）
//   - 使われていない許可
//
// dynamic_sql は WHERE 句などを実行時に組み立てる関数の登録で、表名の差込みは登録しても通らない。
//
// 戻り値: 0 = 違反なし、1 = 違反あり、2 = 検査できない

import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs'
import { join, relative } from 'node:path'

const SRC = process.env.SRC_DIR ?? 'llmlb/src'
const MIGRATIONS = process.env.MIGRATIONS_DIR ?? 'llmlb/migrations'
const RULES = process.env.RULES ?? 'scripts/checks/audit-separation.json'

for (const path of [SRC, MIGRATIONS, RULES]) {
  if (!existsSync(path)) {
    console.error(`✗ 検査対象が見つかりません: ${path}`)
    process.exit(2)
  }
}

let rules
try {
  rules = JSON.parse(readFileSync(RULES, 'utf8'))
  for (const key of ['tables', 'types', 'readers', 'writers', 'callers', 'boundaries', 'dynamic_sql']) {
    if (!Array.isArray(rules[key])) throw new Error(`${key} がありません`)
  }
} catch (error) {
  console.error(`✗ 検査規則を読めません: ${error.message}`)
  process.exit(2)
}

const failures = new Set()
const fail = (where, message) => failures.add(`✗ ${where}: ${message}`)

function walk(dir, extension) {
  return readdirSync(dir)
    .sort()
    .flatMap((name) => {
      const path = join(dir, name)
      if (statSync(path).isDirectory()) return walk(path, extension)
      return name.endsWith(extension) ? [path] : []
    })
}

const slash = (path) => path.replaceAll('\\', '/')
const word = (name) => new RegExp(`(?<![\\w])${name}(?![\\w])`)

/** コメントを除き、文字列の中身を同じ長さの空白に置いた code と、文字列の一覧を返す。 */
function scan(source) {
  const strings = []
  let code = ''
  let at = 0
  const blank = (text) => text.replace(/[^\n]/g, ' ')
  while (at < source.length) {
    const rest = source.slice(at, at + 400)
    let match
    if (rest.startsWith('//')) {
      const end = source.indexOf('\n', at)
      const text = source.slice(at, end < 0 ? source.length : end)
      code += blank(text)
      at += text.length
    } else if (rest.startsWith('/*')) {
      let depth = 0
      let end = at
      do {
        if (source.startsWith('/*', end)) {
          depth += 1
          end += 2
        } else if (source.startsWith('*/', end)) {
          depth -= 1
          end += 2
        } else end += 1
      } while (depth > 0 && end < source.length)
      code += blank(source.slice(at, end))
      at = end
    } else if (!/\w/.test(source[at - 1] ?? '') && (match = /^b?r(#*)"/.exec(rest))) {
      const start = at + match[0].length
      const close = source.indexOf(`"${match[1]}`, start)
      const end = close < 0 ? source.length : close
      strings.push({ at, end: end + 1 + match[1].length, text: source.slice(start, end) })
      code += `"${blank(source.slice(at + 1, end + match[1].length))}"`
      at = end + 1 + match[1].length
    } else if (source[at] === '"') {
      let end = at + 1
      while (end < source.length && source[end] !== '"') end += source[end] === '\\' ? 2 : 1
      const text = source
        .slice(at + 1, end)
        .replace(/\\\r?\n\s*/g, '')
        .replace(/\\u\{([0-9a-fA-F_]+)\}|\\x([0-9a-fA-F]{2})/g, (_, u, x) =>
          String.fromCodePoint(parseInt((u ?? x).replaceAll('_', ''), 16)),
        )
        .replace(/\\([nrt"'\\0])/g, (_, c) => ({ n: '\n', r: '\r', t: '\t', 0: '\0' })[c] ?? c)
      strings.push({ at, end: end + 1, text })
      code += `"${blank(source.slice(at + 1, end))}"`
      at = end + 1
    } else if ((match = /^'(?:\\(?:u\{[^}]*\}|x..|.)|[^'\\])'/u.exec(rest))) {
      code += blank(match[0])
      at += match[0].length
    } else {
      code += source[at]
      at += 1
    }
  }
  return { code, strings }
}

/** open の位置の括弧に対応する閉じ括弧の次の位置。 */
function closing(code, open) {
  const pairs = { '{': '}', '(': ')', '[': ']' }
  const [left, right] = [code[open], pairs[code[open]]]
  let depth = 0
  for (let at = open; at < code.length; at += 1) {
    if (code[at] === left) depth += 1
    else if (code[at] === right && (depth -= 1) === 0) return at + 1
  }
  return code.length
}

/** 項目の終わり。`;` か、最初の `{…}` のうち先に来る方。 */
function itemEnd(code, start) {
  for (let at = start; at < code.length; at += 1) {
    if (code[at] === ';') return at + 1
    if (code[at] === '{') return closing(code, at)
    if (code[at] === '(' || code[at] === '[') at = closing(code, at) - 1
  }
  return code.length
}

function load(path) {
  let { code, strings } = scan(readFileSync(path, 'utf8'))
  // #[cfg(test)] の項目は製品に入らない
  for (let match; (match = /#\[cfg\(test\)\]/.exec(code)); ) {
    const start = match.index
    const end = itemEnd(code, start + match[0].length)
    code = code.slice(0, start) + code.slice(start, end).replace(/[^\n]/g, ' ') + code.slice(end)
    strings = strings.filter((s) => s.at < start || s.at >= end)
  }
  const functions = []
  for (const match of code.matchAll(/\bfn\s+(\w+)/g)) {
    functions.push({
      name: match[1],
      start: match.index,
      body: match.index + match[0].length,
      end: itemEnd(code, match.index + match[0].length),
    })
  }
  const file = slash(relative(SRC, path))
  const line = (at) => `${slash(SRC)}/${file}:${code.slice(0, at).split('\n').length}`
  const owner = (at) => functions.findLast((f) => f.start <= at && at < f.end)
  return { file, code, strings, functions, line, owner }
}

const isTest = (path) => /(^|\/)tests(\.rs$|\/)|_tests?\.rs$/.test(slash(relative(SRC, path)))
const files = walk(SRC, '.rs').filter((path) => !isTest(path)).map(load)
const migrations = walk(MIGRATIONS, '.sql').map((path) => ({
  where: slash(path),
  sql: readFileSync(path, 'utf8').replace(/--[^\n]*/g, ' ').replace(/\/\*[\s\S]*?\*\//g, ' '),
}))

// 対象が空なら、置き場所の変更で検査が素通りしている
if (files.length === 0 || migrations.length === 0) {
  console.error('✗ 検査対象のソースまたはマイグレーションが 0 件です')
  process.exit(2)
}

const used = new Set()
const permits = {
  reader: new Set(rules.readers.map((r) => r.file)),
  writer: new Map(rules.writers.map((r) => [r.file, r.tables])),
  caller: new Map(rules.callers.map((r) => [r.file, r.names])),
  dynamic: new Set(rules.dynamic_sql.map((r) => `${r.file}#${r.function}`)),
  boundary: new Set(rules.boundaries.map((r) => `${r.file}#${r.function}`)),
}

// --- スキーマ: 表の一覧と、監査を読むビュー・トリガー ---
const schema = [
  ...migrations,
  ...files.flatMap((f) => f.strings.map((s) => ({ where: f.line(s.at), sql: s.text, file: f.file }))),
]
const NAME = `(?:\\w+\\.)?["'\`\\[]?(\\w+)["'\`\\]]?`
const tables = new Set(['sqlite_master', 'sqlite_schema', 'sqlite_sequence'])
for (const { sql } of schema) {
  const create = new RegExp(`CREATE\\s+(?:VIRTUAL\\s+|TEMP\\s+|TEMPORARY\\s+)?(?:TABLE|VIEW)\\s+(?:IF\\s+NOT\\s+EXISTS\\s+)?${NAME}`, 'gi')
  for (const match of sql.matchAll(create)) tables.add(match[1])
  for (const match of sql.matchAll(new RegExp(`RENAME\\s+TO\\s+${NAME}`, 'gi'))) tables.add(match[1])
}
for (const name of rules.tables) {
  if (!tables.has(name)) fail(RULES, `表 ${name} はスキーマにありません`)
}
const audit = new Set(rules.tables)
const mentions = (text) => [...audit].filter((name) => new RegExp(word(name).source, 'i').test(text))
for (let size = -1; size !== audit.size; ) {
  size = audit.size
  for (const { where, sql } of schema) {
    const view = new RegExp(`CREATE\\s+(?:TEMP\\s+|TEMPORARY\\s+)?VIEW\\s+(?:IF\\s+NOT\\s+EXISTS\\s+)?${NAME}([^;]*)`, 'gi')
    for (const match of sql.matchAll(view)) {
      if (audit.has(match[1]) || mentions(match[2]).length === 0) continue
      audit.add(match[1])
      fail(where, `ビュー ${match[1]} が監査専用の表 ${mentions(match[2]).join('・')} を読みます`)
    }
  }
}
for (const { where, sql } of schema) {
  const trigger = new RegExp(`CREATE\\s+(?:TEMP\\s+|TEMPORARY\\s+)?TRIGGER\\s+(?:IF\\s+NOT\\s+EXISTS\\s+)?${NAME}[\\s\\S]*?\\sON\\s+${NAME}([\\s\\S]*?)\\bEND\\b\\s*(?:;|$)`, 'gi')
  for (const match of sql.matchAll(trigger)) {
    if (!audit.has(match[2]) && mentions(match[3]).length > 0) {
      fail(where, `${match[2]} のトリガー ${match[1]} が監査専用の表を参照します`)
    }
  }
}

// --- 監査専用の表・型と、それを読む関数・型への参照 ---
const escape = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
// `audit.storage` のような項目の参照は、改行をまたいでも同じ参照として数える
const pattern = (name) =>
  new RegExp(`(?<!\\w)${name.split('.').map(escape).join('\\s*\\.\\s*')}(?!\\w)`, 'g')
for (const name of rules.types) {
  if (!files.some((f) => pattern(name).test(f.code))) {
    fail(RULES, `型・項目 ${name} はソースにありません`)
  }
}

const stem = (file) => file.replace(/(\/mod)?\.rs$/, '').split('/').pop()
const definitions = new Map() // 関数名 → 定義のあるファイル
for (const f of files) {
  f.impls = [...f.code.matchAll(/\bimpl\b(?!\s+\w+\s*[,)>])[^{;()]*?\{/g)].flatMap((match) => {
    const open = match.index + match[0].length - 1
    const header = match[0].replace(/\bwhere\b[\s\S]*/, '{').replace(/<[^<>]*>/g, '').replace(/<[^<>]*>/g, '')
    const type = /(\w+)\s*\{$/.exec(header)?.[1]
    return type ? [{ type, from: open, to: closing(f.code, open) }] : []
  })
  f.implAt = (at) => f.impls.find((i) => i.from <= at && at < i.to)?.type
  for (const fn of f.functions) {
    fn.type = f.implAt(fn.start)
    if (!fn.type) definitions.set(fn.name, [...(definitions.get(fn.name) ?? []), f.file])
  }
}

// メソッドは受け手の型が呼出し側に現れないことがあるため、監査を読むメソッドを持つ型ごと監査専用とみなす。
// 型は状態の項目として持つだけでも名前が現れるので、どこかで必ず参照として見つかる
const types = new Map(rules.types.map((name) => [name, '監査専用の']))
const tainted = new Map() // 自由関数の名前 → 監査を読む定義のあるファイル
let changed = true

const taint = (f, at) => {
  const fn = f.owner(at)
  if (!fn) return
  if (permits.boundary.has(`${f.file}#${fn.name}`)) {
    used.add(`boundary ${f.file}#${fn.name}`)
    return
  }
  if (fn.type) {
    if (types.has(fn.type)) return
    types.set(fn.type, `監査を読む ${fn.name} を持つ`)
  } else {
    const found = tainted.get(fn.name) ?? new Set()
    if (found.has(f.file)) return
    tainted.set(fn.name, found.add(f.file))
  }
  changed = true
}

const reference = (f, at, name, kind) => {
  if (permits.reader.has(f.file)) used.add(`reader ${f.file}`)
  else if ((permits.caller.get(f.file) ?? []).includes(name)) used.add(`caller ${f.file} ${name}`)
  else fail(f.line(at), `${kind} ${name} を参照しています`)
  taint(f, at)
}

for (const f of files) {
  const writable = permits.writer.get(f.file) ?? []
  for (const s of f.strings) {
    for (const name of mentions(s.text)) {
      const rest = s.text.replace(new RegExp(`INSERT\\s+INTO\\s+${name}(?!\\w)`, 'gi'), ' ')
      if (writable.includes(name) && !new RegExp(word(name).source, 'i').test(rest)) {
        used.add(`writer ${f.file} ${name}`)
      } else reference(f, s.at, name, '監査専用の')
    }
  }
}

while (changed) {
  changed = false
  for (const f of files) {
    for (const [name, kind] of [...types]) {
      for (const match of f.code.matchAll(pattern(name))) {
        // 自分の定義と impl の見出しは参照に数えない
        const before = f.code.slice(Math.max(0, match.index - 60), match.index)
        const own = !rules.types.includes(name) && f.impls.some((i) => i.type === name)
        if (own && !f.owner(match.index)) continue
        if (own && f.implAt(match.index) === name) continue
        if (/\b(?:struct|enum)\s+$/.test(before)) continue
        reference(f, match.index, name, kind)
      }
    }
    for (const [name, sources] of [...tainted]) {
      for (const match of f.code.matchAll(new RegExp(`(?<!\\w)${name}(?!\\w)`, 'g'))) {
        const before = f.code.slice(Math.max(0, match.index - 80), match.index)
        const after = f.code.slice(match.index + name.length, match.index + name.length + 40)
        if (/\bfn\s+$|\.\s*$/.test(before)) continue
        const qualifier = /(\w+)\s*::\s*$/.exec(before)?.[1]
        const called = /^\s*(?:::\s*<[^>]*>\s*)?\(/.test(after)
        const passed = /[(,]\s*$/.test(before) && /^\s*[,)]/.test(after)
        const places = definitions.get(name)
        if (qualifier) {
          // 監査を読まない同名の関数を持つモジュールか、型の関連関数なら別物。別名は判定できないので数える
          if (/^[A-Z]/.test(qualifier)) continue
          const found = [...sources].map(stem)
          if (!found.includes(qualifier) && places.map(stem).includes(qualifier)) continue
        } else {
          if (!called && !passed) continue
          if (places.includes(f.file) ? !sources.has(f.file) : false) continue
          const imported = new RegExp(`\\buse\\s[^;]*(?:(?<!\\w)${name}(?!\\w)|\\*)[^;]*;`).test(f.code)
          if (!sources.has(f.file) && !imported) continue
        }
        reference(f, match.index, name, `監査を読む関数（${[...sources].join('・')}）`)
      }
    }
  }
}

// --- 参照先を読み取れない SQL ---
const SQL = /\b(SELECT|INSERT|UPDATE|DELETE|REPLACE|WITH|CREATE|ALTER|DROP)\b/
const position = /\b(?:FROM|JOIN|INTO|UPDATE|TABLE)\s+/gi
const exempt = (f, at) => {
  const key = `${f.file}#${f.owner(at)?.name ?? '-'}`
  if (permits.reader.has(f.file)) return true
  if (!permits.dynamic.has(key)) return false
  used.add(`dynamic ${key}`)
  return true
}
for (const f of files) {
  for (const s of f.strings) {
    const pieces = /\bconcat!\s*\(\s*(?:"\s*"\s*,\s*)*$/.test(f.code.slice(0, s.at))
    if (!SQL.test(s.text) && !/\b(FROM|JOIN|INTO)\b/.test(s.text)) continue
    if (pieces && !permits.reader.has(f.file)) fail(f.line(s.at), 'SQL を concat! で分割しています')
    for (const match of s.text.matchAll(position)) {
      const rest = s.text.slice(match.index + match[0].length)
      const name = /^["'`[]?(\w*)["'`\]]?/.exec(rest)
      const tail = rest.slice(name[0].length)
      const unknown = tail.startsWith('{') || (tail === '' && !tables.has(name[1]))
      if (unknown && SQL.test(s.text) && !permits.reader.has(f.file)) {
        fail(f.line(s.at), `SQL の表名を読み取れません: ${match[0].trim()} ${rest.slice(0, 30)}`)
      }
    }
    if (/\b(?:FROM|JOIN|INTO|UPDATE)\s*$/.test(s.text) && !permits.reader.has(f.file)) {
      fail(f.line(s.at), 'SQL の表名が文字列の外にあります')
    }
  }
  // 固定の文字列・定数以外を渡す実行は、組み立てた SQL の参照先を確認してから登録する
  const execute = /\b(?:(?:query|query_as|query_scalar|query_with|query_as_with|query_scalar_with|raw_sql)(?!\w)|QueryBuilder\s*(?:::\s*<[^>]*>\s*)?::\s*(?:new|with_arguments))\s*(?:::\s*<)?/g
  for (const match of f.code.matchAll(execute)) {
    if (/[.\w]\s*$/.test(f.code.slice(Math.max(0, match.index - 2), match.index))) continue
    if (/\bfn\s+$/.test(f.code.slice(Math.max(0, match.index - 8), match.index))) continue
    let at = match.index + match[0].length
    if (match[0].trimEnd().endsWith('<')) {
      for (let depth = 1; depth > 0 && at < f.code.length; at += 1) {
        if (f.code[at] === '<') depth += 1
        else if (f.code[at] === '>' && f.code[at - 1] !== '-') depth -= 1
      }
    }
    const open = /^\s*\(\s*&?\s*/.exec(f.code.slice(at))
    if (!open) continue
    const argument = at + open[0].length
    if (f.strings.some((s) => s.at === argument)) continue
    const constant = /^([A-Z][A-Z0-9_]*)\s*[,)]/.exec(f.code.slice(argument))
    if (constant && files.some((g) => new RegExp(`\\bconst\\s+${constant[1]}\\s*:[^=]*=\\s*"`).test(g.code))) continue
    if (!exempt(f, match.index)) {
      fail(f.line(match.index), `実行時に組み立てた SQL です（関数 ${f.owner(match.index)?.name ?? '-'}）。参照先を確認して ${RULES} に登録してください`)
    }
  }
}

// --- 使われていない許可 ---
const expected = [
  ...rules.readers.map((r) => `reader ${r.file}`),
  ...rules.writers.flatMap((r) => r.tables.map((t) => `writer ${r.file} ${t}`)),
  ...rules.callers.flatMap((r) => r.names.map((n) => `caller ${r.file} ${n}`)),
  ...rules.boundaries.map((r) => `boundary ${r.file}#${r.function}`),
  ...rules.dynamic_sql.map((r) => `dynamic ${r.file}#${r.function}`),
]
for (const entry of expected) {
  if (!used.has(entry)) fail(RULES, `使われていない許可です: ${entry}`)
}
for (const key of ['readers', 'writers', 'callers', 'boundaries', 'dynamic_sql']) {
  for (const entry of rules[key]) {
    if (!entry.reason) fail(RULES, `理由のない許可です: ${key} ${entry.file}`)
  }
}

if (failures.size > 0) {
  for (const message of failures) console.error(message)
  process.exit(1)
}
console.log(
  `✓ audit-separation: 監査専用の表 ${rules.tables.length} 個を読むのは許可された ${rules.readers.length} ファイルだけです（検査 ${files.length} ファイル、間接参照の対象 ${tainted.size} 関数）`,
)
