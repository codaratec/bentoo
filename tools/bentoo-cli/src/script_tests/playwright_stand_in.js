// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// bentoo's reviewed stand-in for the Playwright module.
//
// A browser rig reaches it through the seam every one of them already has,
// `process.env.PLAYWRIGHT_MODULE || 'playwright'`, which the driver points at
// this module for an admitted rig. The rig's body is unchanged; what changes is
// where its calls go. Nothing here touches a browser: an object is an id, a
// method is one numbered request on the browser channel, and the driver
// executes it with the Chrome DevTools Protocol on a page it owns. That is
// where the waiting lives too — this worker has no timers.
//
// What the channel carries is a reviewed list on the driver (method names, the
// files a page may load, a call budget); anything else is refused there and
// fails the rig. The registration token is private to this module.
const TOKEN = "__BENTOO_BROWSER_TOKEN__"
const channel = globalThis.__bentooBrowser
const unsupported = (what) => Promise.reject(new Error('bentoo Playwright stand-in does not support ' + what))
const closed = () => new Error('Target page, context or browser has been closed')

// ---- values across the channel: JSON plus the numbers JSON lacks ----
const revive = (value) => {
  if (Array.isArray(value)) return value.map(revive)
  if (value && typeof value === 'object') {
    const keys = Object.keys(value)
    if (keys.length === 1) {
      if (keys[0] === '\u0000n') return Number(value['\u0000n'])
      if (keys[0] === '\u0000b') return BigInt(value['\u0000b'])
    }
    const out = {}
    for (const key of keys) out[key] = revive(value[key])
    return out
  }
  return value
}
// The argument travels as the JSON value itself, not as its text: the page
// script reads it back with `revive`.
const serialize = (value) => JSON.parse(JSON.stringify(value === undefined ? null : value, (key, x) =>
  (typeof x === 'number' && !Number.isFinite(x)) || Object.is(x, -0) ? { '\u0000n': String(x) }
    : typeof x === 'bigint' ? { '\u0000b': String(x) }
      : typeof x === 'function' ? undefined : x))
const call = async (method, params) => {
  // Where the rig asked for this. A rejection is born in the bootstrap, so
  // its stack would name the channel; the rig's own line is put there, under
  // the whole message — a wait that ran out of time says what it waited for
  // on its later lines.
  const here = new Error().stack.replace(/^Error\s*\n/, '')
  let reply
  try { reply = await channel.call(TOKEN, method, params) }
  catch (error) {
    error.stack = error.name + ': ' + error.message + here
    throw error
  }
  return reply && reply.u === 1 ? undefined : revive(reply.v)
}
// A page function travels as source. Arrow functions and declarations are
// their own expression; a method written shorthand is a member of an object.
const sourceOf = (pageFunction, what) => {
  if (typeof pageFunction !== 'function') throw new TypeError(what + ': expected a function, got ' + typeof pageFunction)
  const source = String(pageFunction)
  return /^\s*(async\s+)?(function\b|\(|class\b|[A-Za-z_$][\w$]*\s*=>)/.test(source)
    ? '(' + source + ')'
    : '({' + source + '})[Object.keys({' + source + '})[0]]'
}
// An init script is a function called with its argument in every document,
// or a program evaluated as written.
const scriptSource = (script, arg, given) => (typeof script !== 'function' ? String(script)
  : '(' + script + ')(' + (given && arg !== undefined ? JSON.stringify(arg) : '') + ')')

// ---- matchers: a RegExp as written, a string as Playwright's glob ----
const escaped = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
const matcher = (url) => {
  if (url instanceof RegExp) return { regex: url.source, flags: url.flags }
  if (typeof url === 'string') {
    let regex = ''
    for (let at = 0; at < url.length;) {
      const c = url[at]
      if (c === '*' && url[at + 1] === '*') { regex += '.*'; at += 2; continue }
      if (c === '*') { regex += '[^/]*'; at += 1; continue }
      if (c === '?') { regex += '[^/]'; at += 1; continue }
      if (c === '{') {
        const end = url.indexOf('}', at)
        if (end !== -1) { regex += '(?:' + url.slice(at + 1, end).split(',').map(escaped).join('|') + ')'; at = end + 1; continue }
      }
      regex += escaped(c)
      at += 1
    }
    return { regex, flags: 'i' }
  }
  throw new TypeError('bentoo Playwright stand-in supports a string or RegExp URL matcher')
}
// Text matches a string (substring, case-insensitive, unless exact) or a RegExp.
const textPattern = (text) => {
  if (text instanceof RegExp) return { regex: text.source, flags: text.flags }
  if (typeof text === 'string') return { text }
  throw new TypeError('bentoo Playwright stand-in supports a string or RegExp text matcher')
}

// ---- selectors become a program the driver resolves in the page ----
const unsupportedSelector = (selector) => new Error('bentoo Playwright stand-in does not support the selector ' + selector)
const ROLE = /^([a-z]+)(?:\[name=(?:"([^"]*)"|'([^']*)'|\/(.+)\/([a-z]*))([is])?\])?$/i
// Playwright's own pseudo-classes inside a CSS selector: `:visible`,
// `:hidden`, `:has-text()`, `:text()`. The selector is cut at the first one;
// what precedes it is CSS, the pseudo is a filter on what that matched, and
// what follows it is queried from there.
const PSEUDOS = /:(visible|hidden)(?![\w-])|:(has-text|text|text-is|text-matches)\(/y
const findPseudo = (selector) => {
  let depth = 0, quote = null
  for (let at = 0; at < selector.length; at++) {
    const c = selector[at]
    if (quote) {
      if (c === '\\') at++
      else if (c === quote) quote = null
      continue
    }
    if (c === '"' || c === "'") quote = c
    else if (c === '[' || c === '(') depth++
    else if (c === ']' || c === ')') depth--
    else if (c === ':' && depth === 0) {
      PSEUDOS.lastIndex = at
      const found = PSEUDOS.exec(selector)
      if (!found) continue
      if (!found[2]) return { at, name: found[1], end: at + found[0].length, argument: undefined }
      let close = -1, nested = 0
      for (let scan = at + found[0].length; scan < selector.length; scan++) {
        const d = selector[scan]
        if (d === '\\') scan++
        else if (d === '"' || d === "'") {
          const end = selector.indexOf(d, scan + 1)
          if (end < 0) return null
          scan = end
        } else if (d === '[') {
          const end = selector.indexOf(']', scan + 1)
          if (end < 0) return null
          scan = end
        } else if (d === '(') nested++
        else if (d === ')' && nested-- === 0) { close = scan; break }
      }
      if (close < 0) throw unsupportedSelector(selector)
      return { at, name: found[2], end: close + 1, argument: selector.slice(at + found[0].length, close) }
    }
  }
  return null
}
const textArgument = (name, argument, selector) => {
  const body = argument.trim()
  const regex = /^\/((?:\\.|[^\\/])+)\/([a-z]*)$/.exec(body)
  if (regex) return { regex: regex[1], flags: regex[2] }
  const quoted = /^(?:"([\s\S]*)"|'([\s\S]*)')$/.exec(body)
  if (quoted) return { text: quoted[1] !== undefined ? quoted[1] : quoted[2], exact: name === 'text' || name === 'text-is' }
  if ((name === 'text-is' || name === 'text-matches') && !regex) throw unsupportedSelector(selector)
  return { text: body }
}
const programOf = (selector) => {
  if (typeof selector !== 'string') throw new TypeError('bentoo Playwright stand-in supports a selector string')
  if (selector.includes(' >> ')) return selector.split(' >> ').flatMap(programOf)
  const engine = /^([a-z]+)=([\s\S]*)$/.exec(selector)
  if (engine) {
    const body = engine[2]
    if (engine[1] === 'css') return programOf(body)
    if (engine[1] === 'id') return [{ id: body }]
    if (engine[1] === 'nth') {
      if (!/^-?\d+$/.test(body)) throw unsupportedSelector(selector)
      return [{ nth: Number(body) }]
    }
    if (engine[1] === 'text') {
      if (/^".*"$/.test(body)) return [{ text: { text: body.slice(1, -1) }, exact: true }]
      const literal = /^'([\s\S]*)'$/.exec(body)
      if (literal) return [{ text: { text: literal[1] }, exact: true }]
      const regex = /^\/(.+)\/([a-z]*)$/.exec(body)
      return [{ text: regex ? { regex: regex[1], flags: regex[2] } : { text: body } }]
    }
    if (engine[1] === 'role' || engine[1] === 'internal:role') {
      const role = ROLE.exec(body)
      if (!role) throw unsupportedSelector(selector)
      const name = role[2] !== undefined ? { text: role[2] } : role[3] !== undefined ? { text: role[3] } : role[4] !== undefined ? { regex: role[4], flags: role[5] || '' } : undefined
      return [{ role: role[1].toLowerCase(), name, exact: role[6] === 's' }]
    }
    throw unsupportedSelector(selector)
  }
  if (/^\/\/|^\.?\//.test(selector) || /:(?:near|left-of|right-of|above|below|nth-match)\(/.test(selector)) throw unsupportedSelector(selector)
  const pseudo = findPseudo(selector)
  if (!pseudo) return [{ css: selector }]
  const before = selector.slice(0, pseudo.at)
  const after = selector.slice(pseudo.end)
  // What follows the pseudo is a combinator and more selector, or nothing:
  // more of the same compound is not spelled.
  if (after && !/^[\s>+~]/.test(after)) throw unsupportedSelector(selector)
  const head = before.trimEnd()
  const lead = !head ? [{ css: '*' }]
    : /[\s>+~]$/.test(before) ? [{ css: head + ' *' }]
      : programOf(head)
  // `:has-text()` looks at everything inside the element; `:text()` matches
  // the element that carries the text itself, the innermost one that does.
  const argument = pseudo.argument === undefined ? undefined : textArgument(pseudo.name, pseudo.argument, selector)
  const filter = pseudo.name === 'visible' ? { filterVisible: true }
    : pseudo.name === 'hidden' ? { filterHidden: true }
      : pseudo.name === 'has-text' ? { filterText: argument }
        : { filterOwn: argument, exact: argument.exact === true }
  return [...lead, filter, ...(after ? programOf(':scope' + after) : [])]
}
const stepsOf = {
  getByRole: (role, options = {}) => [{ role: String(role).toLowerCase(), name: options.name === undefined ? undefined : textPattern(options.name), exact: options.exact === true }],
  getByText: (text, options = {}) => [{ text: textPattern(text), exact: options.exact === true }],
  getByLabel: (text, options = {}) => [{ label: textPattern(text), exact: options.exact === true }],
  getByTitle: (text, options = {}) => [{ title: textPattern(text), exact: options.exact === true }],
  getByPlaceholder: (text, options = {}) => [{ placeholder: textPattern(text), exact: options.exact === true }],
  getByAltText: (text, options = {}) => [{ alt: textPattern(text), exact: options.exact === true }],
  getByTestId: (id) => [{ testId: String(id) }],
}
const shown = (first) => (first instanceof RegExp ? String(first) : JSON.stringify(first))
// The `hasText`, `hasNotText`, `has` and `hasNot` options, as filter steps.
const filtersOf = (options = {}) => {
  const steps = []
  if (options.hasText !== undefined) steps.push({ filterText: textPattern(options.hasText), exact: options.exact === true })
  if (options.hasNotText !== undefined) steps.push({ filterNotText: textPattern(options.hasNotText), exact: options.exact === true })
  if (options.has !== undefined) steps.push({ filterHas: options.has._program })
  if (options.hasNot !== undefined) steps.push({ filterNotHas: options.hasNot._program })
  return steps
}

class Emitter {
  constructor() { this._handlers = new Map() }
  on(event, handler) {
    if (!this._handlers.has(event)) this._handlers.set(event, new Set())
    this._handlers.get(event).add(handler)
    return this
  }
  once(event, handler) {
    const once = (...args) => { this.off(event, once); handler(...args) }
    return this.on(event, once)
  }
  off(event, handler) { this._handlers.get(event)?.delete(handler); return this }
  _emit(event, ...args) { for (const handler of this._handlers.get(event) || []) handler(...args) }
}
const fromDriver = (data) => Object.assign(new Error(String(data.message)), { stack: data.stack || undefined })

const pages = new Map()
const contexts = new Map()
const routes = new Map()
const sockets = new Map()
let nextRoute = 1
const addRoute = (list, scope, id, url, handler) => {
  const info = matcher(url)
  const route = nextRoute++
  routes.set(route, handler)
  list.unshift({ info, route, handler })
  return call(scope + '.route', { [scope]: id, route, ...info })
}

class Response {
  constructor(data) { this._data = data }
  status() { return this._data.status }
  ok() { return this._data.status >= 200 && this._data.status <= 299 }
  url() { return this._data.url }
  headers() { return { ...this._data.headers } }
  request() { return new Request(this._data.request || { url: this._data.url, method: 'GET', headers: {} }) }
  async text() { return unsupported('Response.text()') }
}
class Request {
  constructor(data) { this._data = data }
  url() { return this._data.url }
  method() { return this._data.method }
  headers() { return { ...(this._data.headers || {}) } }
  postData() { return this._data.postData === undefined ? null : this._data.postData }
  postDataJSON() { return JSON.parse(this.postData() || 'null') }
  resourceType() { return this._data.resourceType || 'other' }
}
class Route {
  constructor(id, request) { this._id = id; this._request = new Request(request); this._handled = false }
  request() { return this._request }
  _handle(method, params) {
    if (this._handled) return Promise.reject(new Error('Route is already handled!'))
    this._handled = true
    return call(method, { route: this._id, ...params })
  }
  async continue(options = {}) { return this._handle('route.continue', { headers: options.headers || null, method: options.method || null }) }
  async abort(options = {}) { return this._handle('route.abort', { errorCode: options.errorCode || 'failed' }) }
  async fulfill(options = {}) {
    if (options.path !== undefined) return unsupported('route.fulfill({ path }): the stand-in cannot read a file')
    let body = null
    if (options.json !== undefined) body = { text: JSON.stringify(options.json) }
    else if (typeof options.body === 'string') body = { text: options.body }
    else if (options.body !== undefined) {
      const bytes = new Uint8Array(options.body)
      let binary = ''
      for (let at = 0; at < bytes.length; at += 0x8000) binary += String.fromCharCode.apply(null, bytes.subarray(at, at + 0x8000))
      body = { base64: btoa(binary) }
    }
    return this._handle('route.fulfill', { status: options.status === undefined ? 200 : options.status, headers: options.headers || {}, contentType: options.contentType || null, body })
  }
}
class Dialog {
  constructor(page, id, data) { this._page = page; this._id = id; this._data = data }
  page() { return this._page }
  type() { return this._data.type }
  message() { return this._data.message }
  defaultValue() { return this._data.defaultValue }
  async accept(promptText) { return call('dialog.accept', { page: this._page._id, dialog: this._id, promptText: promptText === undefined ? null : String(promptText) }) }
  async dismiss() { return call('dialog.dismiss', { page: this._page._id, dialog: this._id }) }
}
class WebSocketRoute {
  constructor(page, id, url) { this._page = page; this._id = id; this._url = url; this._handlers = []; this._opened = false; this._closed = false }
  url() { return this._url }
  onMessage(handler) { this._handlers.push(handler) }
  async send(data) { return call('websocket.send', { page: this._page._id, socket: this._id, data: typeof data === 'string' ? data : String(data) }) }
  async close(options = {}) { this._closed = true; return call('websocket.close', { page: this._page._id, socket: this._id, code: options.code === undefined ? 1000 : options.code, reason: options.reason || '' }) }
  async connectToServer() { return unsupported('routeWebSocket connectToServer(): the browser channel never reaches a network') }
  _open() { this._opened = true; return call('websocket.open', { page: this._page._id, socket: this._id }) }
  _deliver(data) { for (const handler of this._handlers) handler(data) }
}
const matches = (info, url) => new RegExp(info.regex, info.flags || '').test(url)

class Keyboard {
  constructor(page) { this._page = page }
  async press(key, options = {}) { return call('keyboard.press', { page: this._page._id, key, delay: options.delay || 0 }) }
  async type(text, options = {}) { return call('keyboard.type', { page: this._page._id, text: String(text), delay: options.delay || 0 }) }
  async insertText(text) { return call('keyboard.insertText', { page: this._page._id, text: String(text) }) }
  async down(key) { return call('keyboard.down', { page: this._page._id, key }) }
  async up(key) { return call('keyboard.up', { page: this._page._id, key }) }
}
class Mouse {
  constructor(page) { this._page = page }
  async move(x, y, options = {}) { return call('mouse.move', { page: this._page._id, x, y, steps: options.steps || 1 }) }
  async click(x, y, options = {}) { return call('mouse.click', { page: this._page._id, x, y, button: options.button || 'left', clickCount: options.clickCount || 1, delay: options.delay || 0 }) }
  async dblclick(x, y, options = {}) { return this.click(x, y, { ...options, clickCount: 2 }) }
  async down(options = {}) { return call('mouse.down', { page: this._page._id, button: options.button || 'left', clickCount: options.clickCount || 1 }) }
  async up(options = {}) { return call('mouse.up', { page: this._page._id, button: options.button || 'left', clickCount: options.clickCount || 1 }) }
  async wheel(deltaX, deltaY) { return call('mouse.wheel', { page: this._page._id, deltaX, deltaY }) }
}

class Locator {
  constructor(page, program, index, label) { this._page = page; this._program = program; this._index = index; this._label = label }
  toString() { return this._label }
  _at(index) { return new Locator(this._page, this._program, index, this._label + ' >> nth=' + index) }
  // `nth` binds where it was written: what follows `.first()` is looked up
  // inside the first match, not used to pick the first of its own matches.
  get _picked() { return [...this._program, ...(this._index === null ? [] : [{ nth: this._index }])] }
  _chained(steps, label) { return new Locator(this._page, [...this._picked, ...steps], null, this._label + ' >> ' + label) }
  first() { return this._at(0) }
  last() { return this._at(-1) }
  nth(index) { return this._at(Math.trunc(Number(index)) || 0) }
  locator(selector, options) { return this._chained([...programOf(selector), ...filtersOf(options)], 'locator(' + JSON.stringify(selector) + ')') }
  filter(options = {}) {
    const steps = filtersOf(options)
    if (!steps.length) throw new TypeError('Locator.filter: one of hasText, hasNotText, has, hasNot is required')
    return this._chained(steps, 'filter()')
  }
  page() { return this._page }
  _params() { return { page: this._page._id, program: this._program, index: this._index, label: this._label } }
  _action(method, options, extra) { return call(method, { ...this._params(), timeout: this._page._timeout(options), ...extra }) }
  async count() { return call('locator.count', this._params()) }
  _read(read, name) { return call('locator.read', { ...this._params(), read, name: name === undefined ? null : name }) }
  textContent() { return this._read('textContent') }
  innerText() { return this._read('innerText') }
  getAttribute(name) { return this._read('getAttribute', name) }
  inputValue() { return this._read('inputValue') }
  isVisible() { return this._read('isVisible') }
  isHidden() { return this._read('isHidden') }
  isEnabled() { return this._read('isEnabled') }
  isDisabled() { return this._read('isDisabled') }
  isChecked() { return this._read('isChecked') }
  boundingBox() { return this._read('boundingBox') }
  allTextContents() { return this._read('allTextContents') }
  allInnerTexts() { return this._read('allInnerTexts') }
  async all() { const count = await this.count(); return Array.from({ length: count }, (_, at) => this._at(at)) }
  waitFor(options = {}) { return this._action('locator.waitFor', options, { state: options.state || 'visible' }) }
  click(options = {}) {
    return this._action('locator.click', options, { button: options.button || 'left', clickCount: options.clickCount || 1, modifiers: options.modifiers || [], position: options.position || null, force: options.force === true, delay: options.delay || 0 })
  }
  dblclick(options = {}) {
    return this._action('locator.click', options, { button: 'left', clickCount: 2, modifiers: options.modifiers || [], position: options.position || null, force: options.force === true, delay: options.delay || 0 })
  }
  hover(options = {}) { return this._action('locator.hover', options, { position: options.position || null, force: options.force === true }) }
  tap(options = {}) { return this._action('locator.click', options, { button: 'left', clickCount: 1, modifiers: [], position: options.position || null, force: options.force === true, delay: 0 }) }
  focus(options = {}) { return this._action('locator.focus', options, {}) }
  fill(value, options = {}) { return this._action('locator.fill', options, { value: String(value) }) }
  press(key, options = {}) { return this._action('locator.press', options, { key, delay: options.delay || 0 }) }
  type(text, options = {}) { return this._action('locator.type', options, { text: String(text), delay: options.delay || 0 }) }
  pressSequentially(text, options = {}) { return this.type(text, options) }
  selectOption(values, options = {}) { return this._action('locator.selectOption', options, { values: (Array.isArray(values) ? values : [values]).map(String) }) }
  _set(checked, options) { return this._action('locator.setChecked', options, { checked }) }
  check(options = {}) { return this._set(true, options) }
  uncheck(options = {}) { return this._set(false, options) }
  setChecked(checked, options = {}) { return this._set(!!checked, options) }
  scrollIntoViewIfNeeded(options = {}) { return this._action('locator.scrollIntoViewIfNeeded', options, {}) }
  dispatchEvent(type, options = {}) { return this._action('locator.dispatchEvent', options, { type: String(type) }) }
  _evaluate(all, pageFunction, arg, given, what) {
    return call('locator.evaluate', { ...this._params(), all, source: sourceOf(pageFunction, what), arg: serialize(arg), hasArg: given })
  }
  evaluate(pageFunction, arg) { return this._evaluate(false, pageFunction, arg, arguments.length > 1, 'locator.evaluate()') }
  evaluateAll(pageFunction, arg) { return this._evaluate(true, pageFunction, arg, arguments.length > 1, 'locator.evaluateAll()') }
  evaluateHandle() { return unsupported('locator.evaluateHandle()') }
  screenshot() { return unsupported('locator.screenshot()') }
  elementHandle() { return unsupported('Locator.elementHandle()') }
  and(locator) { return new Locator(this._page, [...this._picked, { intersect: locator._picked }], null, this._label + ' and ' + locator._label) }
  or(locator) { return new Locator(this._page, [{ union: [this._picked, locator._picked] }], null, this._label + ' or ' + locator._label) }
}
for (const [name, steps] of Object.entries(stepsOf)) {
  Locator.prototype[name] = function (first, options) { return this._chained([...steps(first, options), ...filtersOf(options)], name + '(' + shown(first) + ')') }
}

class Frame {
  constructor(page) { this._page = page }
  page() { return this._page }
  url() { return this._page.url() }
  evaluate(pageFunction) { return this._page.evaluate(...arguments) }
  waitForFunction(pageFunction) { return this._page.waitForFunction(...arguments) }
  locator(selector) { return this._page.locator(selector) }
}

class Page extends Emitter {
  constructor(context, id) {
    super()
    this._context = context
    this._id = id
    this._closed = false
    this._defaultTimeout = 30000
    this._routes = []
    this._socketRoutes = []
    this.keyboard = new Keyboard(this)
    this.mouse = new Mouse(this)
    this.touchscreen = { tap: (x, y) => call('page.tap', { page: this._id, x, y }) }
    this._frame = new Frame(this)
  }
  context() { return this._context }
  _timeout(options) { return options && Number.isFinite(options.timeout) ? options.timeout : this._defaultTimeout }
  setDefaultTimeout(timeout) { this._defaultTimeout = timeout; return this }
  setDefaultNavigationTimeout(timeout) { this._defaultTimeout = timeout; return this }
  async _ensure() { if (this._closed) throw closed() }
  async goto(url, options = {}) {
    await this._ensure()
    const data = await call('page.goto', { page: this._id, url: String(url), waitUntil: options.waitUntil || 'load', timeout: this._timeout(options) })
    return data === null ? null : new Response(data)
  }
  async reload(options = {}) {
    await this._ensure()
    const data = await call('page.reload', { page: this._id, waitUntil: options.waitUntil || 'load', timeout: this._timeout(options) })
    return data === null ? null : new Response(data)
  }
  async evaluate(pageFunction) {
    await this._ensure()
    return call('page.evaluate', { page: this._id, source: sourceOf(pageFunction, 'page.evaluate'), arg: serialize(arguments[1]), hasArg: arguments.length > 1 })
  }
  async evaluateHandle() { return unsupported('page.evaluateHandle()') }
  async _evalAll(selector, pageFunction, what, arg, given) {
    await this._ensure()
    return call('page.evalAll', { page: this._id, program: programOf(selector), all: what === 'page.$$eval', source: sourceOf(pageFunction, what), arg: serialize(arg), hasArg: given })
  }
  $eval(selector, pageFunction, arg) { return this._evalAll(selector, pageFunction, 'page.$eval', arg, arguments.length > 2) }
  $$eval(selector, pageFunction, arg) { return this._evalAll(selector, pageFunction, 'page.$$eval', arg, arguments.length > 2) }
  async $() { return unsupported('page.$(): element handles') }
  async $$() { return unsupported('page.$$(): element handles') }
  async waitForFunction(pageFunction) {
    await this._ensure()
    const value = await call('page.waitForFunction', {
      page: this._id,
      source: sourceOf(pageFunction, 'page.waitForFunction'),
      arg: serialize(arguments[1]),
      hasArg: arguments.length > 1,
      timeout: this._timeout(arguments[2]),
      interval: arguments[2] && Number.isFinite(arguments[2].polling) ? arguments[2].polling : null,
    })
    // The original returns a handle to the truthy value, not the value.
    return { __bentooHandle: true, jsonValue: async () => value, toString: () => 'JSHandle:' + (typeof value) }
  }
  async waitForTimeout(timeout) { await this._ensure(); return call('page.waitForTimeout', { page: this._id, ms: Math.max(0, Number(timeout) || 0) }) }
  async waitForSelector(selector, options = {}) {
    await this._ensure()
    // The page-level wait is not strict unless asked: it resolves to the
    // first match, as it does under Playwright.
    await this._actionWait(programOf(selector), 'selector(' + JSON.stringify(selector) + ')', options, options.strict !== true)
    return { __bentooHandle: true, __bentooUnsupported: 'element handle' }
  }
  async waitForLocator(locator, options = {}) { await locator.waitFor(options); return locator }
  _actionWait(program, label, options, first) {
    return call('locator.waitFor', { page: this._id, program, index: first ? 0 : null, label, state: options.state || 'visible', timeout: this._timeout(options) })
  }
  async waitForLoadState(state = 'load', options = {}) { await this._ensure(); return call('page.waitForLoadState', { page: this._id, state, timeout: this._timeout(options) }) }
  async waitForURL(url, options = {}) { await this._ensure(); return call('page.waitForURL', { page: this._id, ...matcher(url), timeout: this._timeout(options) }) }
  async waitForEvent(event, options = {}) {
    const known = ['load', 'domcontentloaded', 'networkidle', 'pageerror', 'console', 'request', 'response', 'dialog', 'close']
    if (!known.includes(event)) return unsupported('the ' + JSON.stringify(event) + ' event')
    if (event === 'load' || event === 'domcontentloaded' || event === 'networkidle') return this.waitForLoadState(event, options)
    await this._ensure()
    const item = await call('page.waitForEvent', { page: this._id, event, timeout: this._timeout(options) })
    if (event === 'dialog') return new Dialog(this, item.dialog, item)
    if (event === 'request') return new Request(item.request)
    if (event === 'response') return new Response(item.response)
    if (event === 'pageerror') return fromDriver(item)
    return item
  }
  async url() { await this._ensure(); return call('page.url', { page: this._id }) }
  async title() { await this._ensure(); return call('page.title', { page: this._id }) }
  async content() { await this._ensure(); return call('page.content', { page: this._id }) }
  async setContent(html, options = {}) { await this._ensure(); return call('page.setContent', { page: this._id, html: String(html), waitUntil: options.waitUntil || 'load', timeout: this._timeout(options) }) }
  async setViewportSize(viewport) { await this._ensure(); return call('page.setViewportSize', { page: this._id, width: viewport.width, height: viewport.height }) }
  async addInitScript(script) { await this._ensure(); return call('page.addInitScript', { page: this._id, source: scriptSource(script, arguments[1], arguments.length > 1) }) }
  async addScriptTag(options = {}) {
    await this._ensure()
    if (options.content === undefined) return unsupported('page.addScriptTag() without content')
    return call('page.addScriptTag', { page: this._id, content: String(options.content) })
  }
  async addStyleTag(options = {}) {
    await this._ensure()
    if (options.content === undefined) return unsupported('page.addStyleTag() without content')
    return call('page.addStyleTag', { page: this._id, content: String(options.content) })
  }
  async route(url, handler) { await addRoute(this._routes, 'page', this._id, url, handler) }
  async unroute(url, handler) {
    const info = matcher(url)
    const kept = []
    for (const entry of this._routes) {
      if (entry.info.regex === info.regex && entry.info.flags === info.flags && (!handler || entry.handler === handler)) {
        routes.delete(entry.route)
        await call('page.unroute', { page: this._id, route: entry.route })
      } else kept.push(entry)
    }
    this._routes = kept
  }
  async unrouteAll() {
    for (const entry of this._routes) { routes.delete(entry.route); await call('page.unroute', { page: this._id, route: entry.route }) }
    this._routes = []
  }
  async routeWebSocket(url, handler) { this._socketRoutes.unshift({ info: matcher(url), handler }) }
  async emulateMedia(options = {}) { await this._ensure(); return call('page.emulateMedia', { page: this._id, media: options.media || null, colorScheme: options.colorScheme || null, reducedMotion: options.reducedMotion || null }) }
  async bringToFront() { await this._ensure(); return call('page.bringToFront', { page: this._id }) }
  isClosed() { return this._closed }
  opener() { return null }
  async screenshot() { return unsupported('page.screenshot()') }
  frames() { return [this._frame] }
  mainFrame() { return this._frame }
  frameLocator() { return unsupported('page.frameLocator()') }
  locator(selector, options) { return new Locator(this, [...programOf(selector), ...filtersOf(options)], null, 'locator(' + JSON.stringify(selector) + ')') }
  _on(selector, method, extra, options) { return this.locator(selector)._action(method, options, extra) }
  // The page-level reads are the locator ones on a locator for the selector.
  textContent(selector) { return this.locator(selector).textContent() }
  innerText(selector) { return this.locator(selector).innerText() }
  getAttribute(selector, name) { return this.locator(selector).getAttribute(name) }
  inputValue(selector) { return this.locator(selector).inputValue() }
  isChecked(selector) { return this.locator(selector).isChecked() }
  isDisabled(selector) { return this.locator(selector).isDisabled() }
  isEnabled(selector) { return this.locator(selector).isEnabled() }
  isVisible(selector) { return this.locator(selector).isVisible() }
  isHidden(selector) { return this.locator(selector).isHidden() }
  allTextContents(selector) { return this.locator(selector).allTextContents() }
  allInnerTexts(selector) { return this.locator(selector).allInnerTexts() }
  click(selector, options = {}) { return this._on(selector, 'locator.click', { button: options.button || 'left', clickCount: options.clickCount || 1, modifiers: options.modifiers || [], position: options.position || null, force: options.force === true, delay: options.delay || 0 }, options) }
  dblclick(selector, options = {}) { return this._on(selector, 'locator.click', { button: 'left', clickCount: 2, modifiers: options.modifiers || [], position: options.position || null, force: options.force === true, delay: options.delay || 0 }, options) }
  hover(selector, options = {}) { return this._on(selector, 'locator.hover', { position: options.position || null, force: options.force === true }, options) }
  focus(selector, options = {}) { return this._on(selector, 'locator.focus', {}, options) }
  fill(selector, value, options = {}) { return this._on(selector, 'locator.fill', { value: String(value) }, options) }
  type(selector, text, options = {}) { return this._on(selector, 'locator.type', { text: String(text), delay: options.delay || 0 }, options) }
  press(selector, key, options = {}) { return this._on(selector, 'locator.press', { key, delay: options.delay || 0 }, options) }
  selectOption(selector, values, options = {}) { return this._on(selector, 'locator.selectOption', { values: (Array.isArray(values) ? values : [values]).map(String) }, options) }
  setChecked(selector, checked, options = {}) { return this._on(selector, 'locator.setChecked', { checked: !!checked }, options) }
  check(selector, options = {}) { return this.setChecked(selector, true, options) }
  uncheck(selector, options = {}) { return this.setChecked(selector, false, options) }
  async close() {
    if (this._closed) return
    await call('page.close', { page: this._id })
    this._closeLocally()
  }
  _closeLocally() {
    if (this._closed) return
    this._closed = true
    pages.delete(this._id)
    this._emit('close')
  }
}
for (const [name, steps] of Object.entries(stepsOf)) {
  Page.prototype[name] = function (first, options) { return new Locator(this, steps(first, options), null, name + '(' + shown(first) + ')') }
}

class BrowserContext extends Emitter {
  constructor(browser, id) { super(); this._browser = browser; this._id = id; this._closed = false; this._routes = []; this._socketRoutes = [] }
  browser() { return this._browser }
  pages() { return [...pages.values()].filter((page) => page._context === this) }
  async newPage() {
    if (this._closed) throw closed()
    const page = new Page(this, (await call('context.newPage', { context: this._id })).page)
    pages.set(page._id, page)
    return page
  }
  async addInitScript(script) { await call('context.addInitScript', { context: this._id, source: scriptSource(script, arguments[1], arguments.length > 1) }) }
  async route(url, handler) { await addRoute(this._routes, 'context', this._id, url, handler) }
  async unrouteAll() {
    for (const entry of this._routes) { routes.delete(entry.route); await call('context.unroute', { context: this._id, route: entry.route }) }
    this._routes = []
  }
  async routeWebSocket(url, handler) { this._socketRoutes.unshift({ info: matcher(url), handler }) }
  async close() {
    if (this._closed) return
    await call('context.close', { context: this._id })
    this._closeLocally()
  }
  _closeLocally() {
    if (this._closed) return
    this._closed = true
    for (const page of this.pages()) page._closeLocally()
    contexts.delete(this._id)
    this._emit('close')
  }
  async setOffline(offline) { return call('context.setOffline', { context: this._id, offline: !!offline }) }
  async grantPermissions(permissions) { return call('context.grantPermissions', { context: this._id, permissions: [].concat(permissions).map(String) }) }
  async clearCookies() { return call('context.clearCookies', { context: this._id }) }
  async storageState() { return unsupported('BrowserContext.storageState()') }
}

class Browser extends Emitter {
  constructor(id) { super(); this._id = id; this._closed = false }
  async newContext(options = {}) {
    if (this._closed) throw closed()
    const context = new BrowserContext(this, (await call('browser.newContext', { browser: this._id, viewport: options.viewport === undefined ? { width: 1280, height: 720 } : options.viewport || null, locale: options.locale || null, hasTouch: options.hasTouch === true, timezoneId: options.timezoneId || null })).context)
    contexts.set(context._id, context)
    return context
  }
  async newPage(options) { return (await this.newContext(options)).newPage() }
  contexts() { return [...contexts.values()].filter((context) => context._browser === this) }
  async close() {
    if (this._closed) return
    await call('browser.close', { browser: this._id })
    this._closed = true
    for (const context of this.contexts()) context._closeLocally()
    this._emit('disconnected')
  }
  isConnected() { return !this._closed }
  async version() { return call('browser.version', { browser: this._id }) }
  async newBrowserCDPSession() { return unsupported('browser.newBrowserCDPSession()') }
}

// ---- what the driver reports: a route or socket to answer, an event to emit ----
channel.listen((item) => {
  if (item.kind === 'route') {
    const handler = routes.get(item.route)
    if (!handler) return
    const route = new Route(item.network, item.request)
    void Promise.resolve().then(() => handler(route, route.request()))
    return
  }
  if (item.kind === 'websocket') {
    const page = pages.get(item.page)
    if (item.type === 'new') {
      const entry = [...(page ? page._socketRoutes : []), ...(page ? page._context._socketRoutes : [])].find((candidate) => matches(candidate.info, item.url))
      if (!entry) { void call('websocket.refuse', { page: item.page, socket: item.socket }); return }
      const socket = new WebSocketRoute(page, item.socket, item.url)
      sockets.set(item.socket, socket)
      void Promise.resolve().then(() => entry.handler(socket)).then(() => (!socket._closed && !socket._opened ? socket._open() : undefined))
      return
    }
    const socket = sockets.get(item.socket)
    if (item.type === 'message' && socket) socket._deliver(item.data)
    if (item.type === 'closed') sockets.delete(item.socket)
    return
  }
  if (item.kind !== 'event') return
  const { event } = item
  const page = pages.get(item.page)
  if (event === 'dialog') {
    const dialog = new Dialog(page, item.dialog, item)
    if (page && page._handlers.has('dialog')) page._emit('dialog', dialog)
    else void dialog.dismiss()
    return
  }
  if (!page) return
  if (event === 'pageerror') page._emit('pageerror', fromDriver(item))
  else if (event === 'console') page._emit('console', { type: () => item.messageType, text: () => item.text, page: () => page, location: () => item.location || {} })
  else if (event === 'request') page._emit('request', new Request(item.request))
  else if (event === 'response') page._emit('response', new Response(item.response))
  else if (event === 'crash') page._emit('crash')
})

const launchOptions = (options) => {
  const out = { executablePath: options.executablePath === undefined ? null : String(options.executablePath), headless: options.headless !== false, channel: options.channel === undefined ? null : String(options.channel), logger: typeof options.logger }
  const rest = Object.keys(options).filter((key) => !(key in out))
  return rest.length ? { ...out, otherKeys: rest } : out
}
const makeType = (name) => ({
  name,
  executableName: name,
  async launch(options = {}) { return new Browser((await call(name + '.launch', { options: launchOptions(options) })).browser) },
  async launchPersistentContext() { return unsupported('launchPersistentContext(): the browser channel owns its profile') },
  async connect() { return unsupported('connect(): the browser channel owns its browser') },
})
const chromium = makeType('chromium')
const firefox = makeType('firefox')
const webkit = makeType('webkit')
class TimeoutError extends Error {}
const errors = Object.freeze({ TimeoutError })
const devices = Object.freeze({})
const request = Object.freeze({ newContext: () => unsupported('APIRequestContext'), get: () => unsupported('APIRequestContext') })
const playwright = Object.freeze({
  chromium,
  firefox,
  webkit,
  request,
  errors,
  devices,
  selectors: Object.freeze({ setTestIdAttribute: () => unsupported('selectors.setTestIdAttribute()') }),
  _electron: Object.freeze({}),
})
export default playwright
export { chromium, firefox, webkit, request, errors, devices, TimeoutError }
