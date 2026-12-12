#!/usr/bin/env node
// README の対応表が唯一の登録元。未追跡のソースも、追加した時点で検査する。
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '../..')
const read = file => readFileSync(resolve(root, file), 'utf8')
const sources = new Set()
const rows = new Map()
const counts = new Map([['UNREGISTERED', 0], ['MISSING_PATH', 0], ['NO_SPEC', 0]])
const query = process.argv[2]?.replaceAll('\\', '/').replace(/^\.\//, '').replace(/\/$/, '')
const matches = path => !query || path === query || path.startsWith(query + '/')

function warn(kind, path, detail = '') {
  if (!matches(path) && !path.startsWith('specs/')) return
  counts.set(kind, (counts.get(kind) ?? 0) + 1)
  console.warn(`WARN [${kind}] ${path} ${detail}`.trimEnd())
}

function scan(dir, pattern) {
  for (const entry of readdirSync(resolve(root, dir), { withFileTypes: true })) {
    const path = `${dir}/${entry.name}`
    if (entry.isDirectory()) {
      if (entry.name !== 'node_modules' && path !== 'llmlb/src/web/static') scan(path, pattern)
    } else if (pattern.test(path)) {
      sources.add(path)
    }
  }
}

for (const [dir, pattern] of [
  ['llmlb/src', /\.(rs|[cm]?ts|tsx|[cm]?js|jsx|html|css)$/],
  ['llmlb/migrations', /\.sql$/],
]) {
  if (existsSync(resolve(root, dir))) scan(dir, pattern)
}
if (existsSync(resolve(root, 'llmlb/build.rs'))) sources.add('llmlb/build.rs')

const docs = new Map()
for (const dir of readdirSync(resolve(root, 'specs'))) {
  const file = `specs/${dir}/spec.md`
  if (/^SPEC-[0-9a-f]{8}$/.test(dir) && existsSync(resolve(root, file))) {
    docs.set(dir, read(file))
  }
}

const index = 'specs/README.md'
const lines = existsSync(resolve(root, index)) ? read(index).split(/\r?\n/) : []
const start = lines.indexOf('<!-- spec-map:start -->')
const end = lines.indexOf('<!-- spec-map:end -->')
if (start < 0 || end <= start) warn('INVALID_TABLE', index, '対応表の開始・終了位置を確認してください')

for (let i = start + 1; start >= 0 && i < end; i++) {
  const line = lines[i].trim()
  if (!line || line.startsWith('### ') || line.startsWith('| ディレクトリ |') || /^\|[ |:-]+\|$/.test(line)) continue

  const cells = line.split('|').map(s => s.trim())
  const [, directory = '', files = '', specs = '', note] = cells
  const dir = directory.match(/^`(llmlb(?:\/[^`/\\]+)*)`$/)?.[1]
  const names = files.split('、').map(s => s.trim().match(/^`([^`/\\]+)`$/)?.[1])
  const ids = specs === '未仕様' ? [] : specs.split('、').map(s =>
    s.trim().match(/^\[(SPEC-[0-9a-f]{8})\]\(\1\/spec\.md\)$/)?.[1])
  if (cells.length !== 6 || cells[0] || cells[5] || !dir || !note || !names.every(Boolean) || !ids.every(Boolean)) {
    warn('INVALID_ROW', `${index}:${i + 1}`, line)
    continue
  }

  for (const name of names) {
    const path = `${dir}/${name}`
    if (rows.has(path)) warn('DUPLICATE', path, `${index}:${i + 1}`)
    rows.set(path, { ids, note })
    if (!sources.has(path)) warn('MISSING_PATH', path, '登録先がないか検査範囲外です')
    if (!ids.length && !query) warn('NO_SPEC', path, note)
    for (const id of ids) {
      if (!docs.has(id)) warn('MISSING_SPEC', path, id)
    }
  }
}

for (const path of [...sources].sort()) {
  if (!rows.has(path)) warn('UNREGISTERED', path, '対応表に未登録です')
}

// 本文の根拠リンクが逆引きから脱落していないかも確認する。
for (const [id, body] of docs) {
  const cited = new Set([...body.matchAll(/\]\(\.\.\/\.\.\/(llmlb\/[^#)]+)(?:#[^)]+)?\)/g)].map(m => m[1]))
  for (const path of cited) {
    if (!sources.has(path)) warn('MISSING_REFERENCE', path, id)
    else if (!rows.get(path)?.ids.includes(id)) warn('UNMAPPED_REFERENCE', path, id)
  }
}

if (query) {
  const results = [...rows].filter(([path]) => matches(path))
  if (!results.length && !counts.get('UNREGISTERED')) warn('NO_MATCH', query)
  for (const [path, { ids, note }] of results) {
    console.log(`${path}  ${ids.join('、') || '未仕様'}  ${note}`)
  }
} else {
  const summary = [...counts].map(([kind, count]) => `${kind}=${count}`).join(' ')
  console.log(`対象 ${sources.size} 件 / 登録 ${rows.size} 件 / ${summary}`)
}
