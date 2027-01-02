// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
//! Native counterpart of the bento/mail grants and cache browser rig. The
//! original Playwright script is pinned; the real `grants.ts` and `cache.ts`
//! are bundled by the native esbuild and injected beside the built shell over
//! a loopback Rust HTTP origin, with a disk profile so IndexedDB, WebCrypto
//! non-extractable keys and reload/restart persistence are exercised by real
//! Chrome instead of a simulated store.

const JS_HELPERS: &str = r##"(function()  {
  const reqp = (r) => new Promise((res, rej) => { r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error) })
  const T = {
    names: async () => (await indexedDB.databases()).map((d) => d.name),
    /** Open a database that exists (never creating one). */
    async open(name) {
      if (!(await T.names()).includes(name)) return null
      return reqp(indexedDB.open(name))
    },
    /** Every key and value of every store: [{ store, key, value }]. */
    async dump(name) {
      const db = await T.open(name)
      if (!db) return []
      const out = []
      for (const store of db.objectStoreNames) {
        const s = db.transaction(store).objectStore(store)
        const [keys, values] = await Promise.all([reqp(s.getAllKeys()), reqp(s.getAll())])
        keys.forEach((key, i) => out.push({ store, key, value: values[i] }))
      }
      db.close()
      return out
    },
    async write(name, store, value, key) {
      const db = await T.open(name)
      const t = db.transaction(store, 'readwrite')
      const done = new Promise((res, rej) => { t.oncomplete = res; t.onabort = () => rej(t.error) })
      if (key === undefined) t.objectStore(store).put(value); else t.objectStore(store).put(value, key)
      await done
      db.close()
    },
    /** Is `needle` anywhere in a value: any string, any key, any run of bytes (as bytes and as UTF-16)? */
    holds(v, needle, seen = new Set()) {
      if (typeof v === 'string') return v.includes(needle)
      if (typeof v !== 'object' || v === null || seen.has(v)) return false
      seen.add(v)
      const bytes = v instanceof ArrayBuffer ? new Uint8Array(v) : ArrayBuffer.isView(v) ? new Uint8Array(v.buffer, v.byteOffset, v.byteLength) : null
      if (bytes) {
        let latin = ''
        for (let i = 0; i < bytes.length; i++) latin += String.fromCharCode(bytes[i])
        const wide = needle.split('').map((c) => c + '\0').join('')
        return latin.includes(needle) || latin.includes(wide)
      }
      if (typeof CryptoKey !== 'undefined' && v instanceof CryptoKey) return false   // opaque: see the exportKey row
      if (v instanceof Map || v instanceof Set) return [...v].some((x) => T.holds(x, needle, seen))
      return Object.entries(v).some(([k, x]) => k.includes(needle) || T.holds(x, needle, seen))
    },
    /** Does any database of this origin hold `needle`? */
    async anywhere(needle) {
      for (const name of await T.names()) if (T.holds(await T.dump(name), needle)) return name
      return null
    },
    rejects: async (p) => { try { await p; return null } catch (e) { return { name: e?.name, kind: e?.kind, message: String(e?.message) } } },
  }
  window.__t = T
})()"##;
const JS_CONTRACT: &str = r##"(async ({ docId, sealed }) => {
    const { cache: C } = window.__device
    const T = window.__t
    const rows = []
    const ok = (c, m) => rows.push([!!c, m])
    const same = (a, b, m) => ok(JSON.stringify(a) === JSON.stringify(b), `${m}${JSON.stringify(a) === JSON.stringify(b) ? '' : ` (got ${JSON.stringify(a)}, want ${JSON.stringify(b)})`}`)
    const c = await C.openCache({ docId, accountId: 'acc-1', sealed, sourceBudget: 1000 })
    const other = await C.openCache({ docId, accountId: 'acc-2', sealed, sourceBudget: 1000 })
    ok(c.persistent === !sealed, `persistent is ${!sealed}`)
    const box = (id, sort, name = id) => ({ id, name, role: id === 'in' ? 'inbox' : '', parentId: null, total: 0, unread: 0, sort })
    const msg = (id, at, boxes, flags = {}) => ({
      id, blobId: `b-${id}`, threadId: `t-${id}`, mailboxIds: boxes, flags,
      sum: { from: 'a@example.com', fromName: 'A', to: ['me@example.com'], subject: `s ${id}`, date: at, snippet: '', msgid: `<${id}@x>`, refs: [], att: 0, cal: false },
      size: 100, receivedAt: at,
    })
    const ids = (l) => l.map((m) => m.id).join()

    // mailboxes and state
    same(await c.mailboxes(), [], 'no mailboxes at first')
    same(await c.state('mailbox'), '', 'no state at first: the empty string')
    await c.putMailboxes([box('zz', 2), box('in', 0), box('ar', 1, 'Archive')], 'mb-1')
    same((await c.mailboxes()).map((b) => b.id), ['in', 'ar', 'zz'], 'mailboxes come back in sort order')
    same(await c.state('mailbox'), 'mb-1', 'putMailboxes recorded the state with them')
    await c.putMailboxes([{ ...box('ar', 1, 'Archived'), total: 7, unread: 2 }], 'mb-2')
    same((await c.mailboxes()).find((b) => b.id === 'ar'), { id: 'ar', name: 'Archived', role: '', parentId: null, total: 7, unread: 2, sort: 1 }, 'a second put replaces the listed mailbox and keeps the others')
    same((await c.mailboxes()).length, 3, '(three mailboxes)')
    await c.setState('email', 'em-1')
    same([await c.state('email'), await c.state('mailbox')], ['em-1', 'mb-2'], 'the two states are separate')

    // messages
    await c.putMessages([msg('m1', 1000, ['in']), msg('m2', 3000, ['in', 'ar']), msg('m3', 2000, ['ar']), msg('m4', 4000, ['in']), msg('m5', 2000, ['in']), msg('m0', 2000, ['in'])])
    same(ids(await c.messages({ mailboxId: 'in' })), 'm4,m2,m5,m0,m1', 'a mailbox lists newest first (equal times: id descending)')
    same(ids(await c.messages({ mailboxId: 'ar' })), 'm2,m3', 'a message in two mailboxes is listed in both')
    same(ids(await c.messages({})), 'm4,m2,m5,m3,m0,m1', 'no mailbox: every message, newest first')
    same(ids(await c.messages({ mailboxId: 'in', limit: 2 })), 'm4,m2', 'limit takes the newest')
    same(ids(await c.messages({ mailboxId: 'in', before: 3000 })), 'm5,m0,m1', 'before is exclusive')
    same(ids(await c.messages({ mailboxId: 'in', before: 3000, limit: 1 })), 'm5', 'before and limit together')
    same(ids(await c.messages({ limit: 3 })), 'm4,m2,m5', 'limit with no mailbox')
    same(ids(await c.messages({ mailboxId: 'nowhere' })), '', 'an unknown mailbox is empty')
    same(ids(await c.messages({ mailboxId: 'in', limit: 0 })), '', 'limit 0')
    same(await c.message('m2'), msg('m2', 3000, ['in', 'ar']), 'one message by id, exactly as put')
    same(await c.message('nope'), null, 'an unknown id is null')
    await c.putMessages([msg('m1', 5000, ['ar'], { seen: true })])
    same([ids(await c.messages({ mailboxId: 'in' })), ids(await c.messages({ mailboxId: 'ar' }))], ['m4,m2,m5,m0', 'm1,m2,m3'], 'putting a message again replaces it: it leaves its old mailbox and its old place in time')
    same(ids(await other.messages({})), '', 'another account of the same document sees none of it')

    // sources, budget 1000 bytes
    let all = ''
    for (let i = 0; i < 256; i++) all += String.fromCharCode(i)
    await c.putSource('m1', all)
    ok((await c.source('m1')) === all, 'a source round-trips every byte value')
    same(await c.source('m9'), null, 'no source: null')
    same(await T.rejects(c.putSource('m1', 'snow ☃')), { name: 'CacheError', kind: 'invalid', message: 'bentoo/mail: that is not something the mail cache stores' }, 'a source that is not a binary string is refused with a typed error')
    await c.removeMessages(['m1'])
    same([await c.message('m1'), await c.source('m1'), (await c.counts()).bytes], [null, null, 0], 'removing a message removes its source')
    const body = (ch, n) => ch.repeat(n)
    await c.putSource('a', body('a', 400))
    await c.putSource('b', body('b', 400))
    same((await c.counts()).bytes, 800, 'two sources of 400 bytes: 800 held')
    await c.source('a')                         // a is now the most recently read
    await c.putSource('c', body('c', 400))      // 1200 > 1000: one must go
    same([!!(await c.source('a')), !!(await c.source('b')), !!(await c.source('c'))], [true, false, true], 'over the budget, the least recently READ source is evicted (not the oldest written)')
    same((await c.counts()).bytes, 800, 'and the bytes held are back under the budget')
    await c.source('c'); await c.source('a')    // c is now the least recently read
    await c.putSource('d', body('d', 700))      // needs both a and c gone? 800 + 700 = 1500: c, then a
    same([!!(await c.source('a')), !!(await c.source('c')), !!(await c.source('d')), (await c.counts()).bytes], [false, false, true, 700], 'eviction goes on, oldest read first, until the new source fits')
    await c.putSource('d', body('d', 300))
    same([(await c.source('d')).length, (await c.counts()).bytes], [300, 300], 'replacing a source counts its new size, not both')
    await c.putSource('huge', body('h', 1001))
    same([await c.source('huge'), !!(await c.source('d')), (await c.counts()).bytes], [null, true, 300], 'a source larger than the whole budget is not kept, and evicts nothing')
    await other.putSource('o', body('o', 900))
    same([(await c.counts()).bytes, (await other.counts()).bytes, !!(await c.source('d'))], [300, 900, true], 'the budget is per account')

    // removing messages
    await c.putMessages([{ ...msg('m2', 3000, ['in']), flags: { seen: true } }])
    await c.putSource('m4', 'Subject: four\r\n\r\n')
    await c.removeMessages(['m4', 'gone'])
    same([await c.message('m4'), await c.source('m4'), ids(await c.messages({ mailboxId: 'in' })), ids(await c.messages({ mailboxId: 'ar' }))], [null, null, 'm2,m5,m0', 'm3'], 'removeMessages: the message and its source are gone, and a replaced message follows its new mailboxes')
    same(['outbox', 'enqueue', 'done', 'failed', 'applyLocal'].filter((k) => c[k] !== undefined), [], 'there is no outbox to use')

    // removing mailboxes
    await c.putMessages([msg('k1', 100, ['zz']), msg('k2', 200, ['zz', 'in'])])
    await c.putSource('k1', 'Subject: k1\r\n\r\n')
    await c.removeMailboxes(['zz'])
    same([(await c.mailboxes()).map((b) => b.id), await c.message('k1'), await c.source('k1'), (await c.message('k2')).mailboxIds], [['in', 'ar'], null, null, ['in']], 'removing a mailbox: it is gone, a message only in it is gone with its source, a message also elsewhere stays there')

    same((await T.rejects(c.putMessages([{ id: 'bad' }])))?.kind, 'invalid', 'putting something that is not a message is refused')
    same((await T.rejects(c.putMailboxes([{ ...box('q', 1), role: 'junk' }], 's')))?.kind, 'invalid', 'putting a mailbox with an unknown role is refused')

    // counts and clear
    same(await c.counts(), { messages: 5, bytes: 300 }, 'counts: messages and source bytes')
    await c.clear()
    same([await c.counts(), await c.mailboxes(), await c.messages({}), await c.state('mailbox'), await c.state('email'), await c.source('d')],
      [{ messages: 0, bytes: 0 }, [], [], '', '', null], 'clear: nothing of the account is left')
    same([await other.counts(), !!(await other.source('o'))], [{ messages: 0, bytes: 900 }, true], 'and the other account is untouched')
    if (!sealed) {
      const left = (await T.dump('bento-mail-cache')).filter((r) => Array.isArray(r.key) && r.key[0] === docId && r.key[1] === 'acc-1')
      same(left.length, 0, 'no record of the cleared account is left in any store of the database')
    }
    await c.putMessages([msg('z', 1, ['in'])])
    same((await c.counts()).messages, 1, 'the cleared account still works')
    await other.clear(); await c.clear()
    return rows
  })"##;
const JS_PUT: &str = r##"async (g) => {
    const { grants: G } = window.__device
    const b = G.chooseBackend()
    const grants = new G.Grants('doc-1', b)
    await grants.put('acc-1', g)
    return { name: b.name, persistent: grants.persistent, back: await grants.get('acc-1'), dbs: await window.__t.names() }
  }"##;
const JS_AFTER: &str = r##"async () => {
    const { grants: G } = window.__device
    const b = G.chooseBackend()
    const g = await new G.Grants('doc-1', b).get('acc-1')
    return { g, name: b.name, other: await new G.Grants('doc-2', b).get('acc-1') }
  }"##;
const JS_RAW: &str = r##"async ({ token, decoy }) => {
    const T = window.__t
    const recs = await T.dump('bento-mail-grants')
    const grant = recs.find((r) => r.store === 'grants')
    const key = recs.find((r) => r.store === 'key')?.value
    const out = {
      stores: [...new Set(recs.map((r) => r.store))].sort(),
      count: recs.length,
      grantKeys: Object.keys(grant?.value ?? {}).sort().join(),
      ivBytes: grant?.value?.iv?.byteLength,
      ctBytes: grant?.value?.ct?.byteLength,
      holdsToken: T.holds(recs, token),
      holdsBearer: T.holds(recs.filter((r) => r.store === 'grants').map((r) => r.value), 'bearer'),
      isKey: key instanceof CryptoKey,
      extractable: key?.extractable,
      algorithm: key?.algorithm?.name,
      length: key?.algorithm?.length,
      exportRaw: await T.rejects(crypto.subtle.exportKey('raw', key)),
      exportJwk: await T.rejects(crypto.subtle.exportKey('jwk', key)),
    }
    // The search is only worth its "no" if it can say "yes": plant a decoy as
    // a string, as bytes and as UTF-16 bytes, and find each.
    const bytes = new TextEncoder().encode(decoy)
    const wide = new Uint16Array([...decoy].map((c) => c.charCodeAt(0)))
    out.decoys = []
    for (const [k, v] of [['d1', { deep: [{ s: `x${decoy}y` }] }], ['d2', { b: bytes.buffer }], ['d3', { w: wide }]]) {
      await T.write('bento-mail-grants', 'grants', v, k)
      out.decoys.push(T.holds(await T.dump('bento-mail-grants'), decoy))
      const db = await T.open('bento-mail-grants')
      const t = db.transaction('grants', 'readwrite'); t.objectStore('grants').delete(k)
      await new Promise((r) => { t.oncomplete = r }); db.close()
    }
    out.clean = T.holds(await T.dump('bento-mail-grants'), decoy)
    return out
  }"##;
const JS_MOVED: &str = r##"async (g) => {
    const T = window.__t
    const { grants: G } = window.__device
    const b = G.indexedDbBackend()
    const grants = new G.Grants('doc-1', b)
    const k1 = JSON.stringify(['doc-1', 'acc-1']), k2 = JSON.stringify(['doc-1', 'acc-2'])
    const rec = (await T.dump('bento-mail-grants')).find((r) => r.key === k1).value
    await T.write('bento-mail-grants', 'grants', rec, k2)
    const out = { moved: await grants.get('acc-2') }
    out.movedGone = !(await T.dump('bento-mail-grants')).some((r) => r.key === k2)
    out.original = (await grants.get('acc-1'))?.token
    // a record that is not a record, and a plaintext grant someone else wrote
    await T.write('bento-mail-grants', 'grants', 'junk', JSON.stringify(['doc-1', 'acc-3']))
    await T.write('bento-mail-grants', 'grants', g, JSON.stringify(['doc-1', 'acc-4']))
    out.junk = await grants.get('acc-3')
    out.plain = await grants.get('acc-4')
    out.left = (await T.dump('bento-mail-grants')).filter((r) => r.store === 'grants').length
    // two writes of the same grant never share an IV
    const ivs = new Set()
    for (let i = 0; i < 20; i++) {
      await grants.put('acc-1', (await grants.get('acc-1')))
      ivs.add([...(await T.dump('bento-mail-grants')).find((r) => r.key === k1).value.iv].join())
    }
    out.ivs = ivs.size
    return out
  }"##;
const JS_LEAKS: &str = r##"async (token) => {
    const T = window.__t
    const ls = Object.entries({ ...localStorage }).flat().join('\n')
    const ss = Object.entries({ ...sessionStorage }).flat().join('\n')
    return {
      html: document.documentElement.outerHTML.includes(token),
      serialize: window.bento.serialize().includes(token),
      doc: JSON.stringify(window.bento.doc).includes(token),
      localStorage: ls.includes(token),
      sessionStorage: ss.includes(token),
      url: location.href.includes(token) || document.referrer.includes(token),
      cookie: document.cookie.includes(token),
      title: document.title.includes(token),
      history: JSON.stringify(history.state ?? null).includes(token),
      // anything reachable from the app's scripting surface, a few levels down
      bento: (() => {
        const seen = new Set()
        const walk = (v, depth) => {
          if (typeof v === 'string') return v.includes(token)
          if ((typeof v !== 'object' && typeof v !== 'function') || v === null || seen.has(v) || depth > 5 || v instanceof Node) return false
          seen.add(v)
          let names = []
          try { names = Object.getOwnPropertyNames(v) } catch { return false }
          return names.some((k) => { let x; try { x = v[k] } catch { return false } return walk(x, depth + 1) })
        }
        return walk(window.bento, 0)
      })(),
      windowOwn: Object.getOwnPropertyNames(window).some((k) => { try { return typeof window[k] === 'string' && window[k].includes(token) } catch { return false } }),
    }
  }"##;
const JS_PLANTED: &str = r##"async (g) => {
    const T = window.__t
    const { grants: G } = window.__device
    // Something else on the origin swaps the key for one it can export.
    const loose = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, true, ['encrypt', 'decrypt'])
    await T.write('bento-mail-grants', 'key', loose, 'wrap')
    const grants = new G.Grants('doc-1', G.indexedDbBackend())
    const old = await grants.get('acc-1')
    await grants.put('acc-1', g)
    const key = (await T.dump('bento-mail-grants')).find((r) => r.store === 'key').value
    return { old, back: (await grants.get('acc-1'))?.token, extractable: key.extractable, exported: await T.rejects(crypto.subtle.exportKey('raw', key)) }
  }"##;
const JS_FORGOT: &str = r##"async () => {
    const T = window.__t
    const { grants: G } = window.__device
    const grants = new G.Grants('doc-1', G.chooseBackend())
    await grants.forget('acc-1')
    await grants.forget('acc-never')
    return { g: await grants.get('acc-1'), left: (await T.dump('bento-mail-grants')).filter((r) => r.store === 'grants').length }
  }"##;
const JS_FPUT: &str = r##"async (g) => {
    const { grants: G } = window.__device
    const b = G.chooseBackend()
    const grants = new G.Grants('doc-1', b)
    await grants.put('acc-1', g)
    return { origin: location.origin, protocol: location.protocol, name: b.name, persistent: grants.persistent, back: (await grants.get('acc-1'))?.token, dbs: await window.__t.names(), inIdb: await window.__t.anywhere(g.token) }
  }"##;
const JS_FAFTER: &str = r##"async (token) => {
    const { grants: G } = window.__device
    return {
      g: await new G.Grants('doc-1', G.chooseBackend()).get('acc-1'),
      dbs: await window.__t.names(),
      inIdb: await window.__t.anywhere(token),
      ls: Object.entries({ ...localStorage }).flat().join('\n').includes(token),
    }
  }"##;
const JS_STORAGE: &str = r##"async (needle) => ({
    dbs: await window.__t.names(), idb: await window.__t.anywhere(needle),
    ls: Object.entries({ ...localStorage, ...sessionStorage }).flat().join('\n').includes(needle),
    caches: typeof caches === 'undefined' ? 0 : await caches.keys().then((k) => k.length, () => 0),
  })"##;
const JS_USE_CACHE: &str = r##"async (raw) => {
    const { cache: C } = window.__device
    const out = []
    for (const sealed of [false, true]) {
      const c = await C.openCache({ docId: `doc-file-${sealed}`, accountId: 'acc-1', sealed })
      await c.putMailboxes([{ id: 'in', name: 'Inbox', role: 'inbox', parentId: null, total: 1, unread: 0, sort: 0 }], 's1')
      await c.putSource('m1', raw)
      out.push([c.persistent, (await c.mailboxes()).length, await c.source('m1') === raw])
    }
    await C.dropDocument('doc-nothing')
    return out
  }"##;
const JS_READ_CACHE: &str = r##"async () => {
    const c = await window.__device.cache.openCache({ docId: 'doc-file-false', accountId: 'acc-1', sealed: false })
    return [c.persistent, await c.source('m1')]
  }"##;
const JS_DROP_FILE_FALSE: &str = r##"async () => { await window.__device.cache.dropDocument('doc-file-false') }"##;
const JS_SEALED_TRACE: &str = r##"async () => (await window.__t.dump('bento-mail-cache')).filter((r) => r.store !== 'sealed' && window.__t.holds(r, 'doc-c-sealed')).length"##;
const JS_SEED: &str = r##"async () => {
    const { cache: C } = window.__device
    const c = await C.openCache({ docId: 'doc-d', accountId: 'acc-1', sealed: false })
    const sum = (i) => ({ from: 'a@example.com', fromName: 'A', to: [], subject: `s${i}`, date: i, snippet: '', msgid: `<${i}@x>`, refs: [], att: 0, cal: false })
    const list = []
    for (let i = 0; i < 400; i++) list.push({ id: `big-${i}`, blobId: '', threadId: '', mailboxIds: ['big'], flags: {}, size: 1, receivedAt: 10_000 + i, sum: sum(i) })
    for (let i = 0; i < 5; i++) list.push({ id: `small-${i}`, blobId: '', threadId: '', mailboxIds: ['small'], flags: {}, size: 1, receivedAt: 500 + i, sum: sum(i) })
    await c.putMessages(list)
    await c.putMailboxes([{ id: 'big', name: 'Big', role: '', parentId: null, total: 400, unread: 0, sort: 1 }, { id: 'small', name: 'Small', role: 'inbox', parentId: null, total: 5, unread: 0, sort: 0 }], 'mb-9')
    await c.setState('email', 'em-9')
    await c.putSource('small-0', 'Subject: kept\r\n\r\nacross a reload')

    // Count what a listing asks the database for.
    const calls = []
    const wrap = (proto, name, what) => {
      const orig = proto[name]
      proto[name] = function (...args) {
        const r = orig.apply(this, args)
        const entry = { what: `${what}.${name}`, on: this.name, n: null }
        calls.push(entry)
        r.addEventListener('success', () => {
          if (Array.isArray(r.result)) entry.n = r.result.length
          else if (r.result) entry.n = (entry.n ?? 0) + 1      // one per cursor step
        })
        return r
      }
      return () => { proto[name] = orig }
    }
    const undo = [wrap(IDBIndex.prototype, 'getAll', 'index'), wrap(IDBIndex.prototype, 'openCursor', 'index'), wrap(IDBObjectStore.prototype, 'getAll', 'store'),
      wrap(IDBObjectStore.prototype, 'openCursor', 'store'), wrap(IDBObjectStore.prototype, 'get', 'store')]
    const small = await c.messages({ mailboxId: 'small' })
    const smallCalls = calls.splice(0)
    const top = await c.messages({ mailboxId: 'big', limit: 3 })
    const topCalls = calls.splice(0)
    const every = await c.messages({ limit: 2 })
    const everyCalls = calls.splice(0)
    undo.forEach((u) => u())
    return { small: small.map((m) => m.id), smallCalls, top: top.map((m) => m.id), topCalls, every: every.map((m) => m.id), everyCalls }
  }"##;
const JS_BACK: &str = r##"async () => {
    const { cache: C } = window.__device
    const c = await C.openCache({ docId: 'doc-d', accountId: 'acc-1', sealed: false })
    const out = {
      persistent: c.persistent,
      boxes: (await c.mailboxes()).map((b) => b.id),
      states: [await c.state('mailbox'), await c.state('email')],
      small: (await c.messages({ mailboxId: 'small' })).map((m) => m.id),
      top: (await c.messages({ mailboxId: 'big', limit: 2 })).map((m) => m.id),
      source: await c.source('small-0'),
      counts: await c.counts(),
    }
    return out
  }"##;
const JS_GARBAGE: &str = r##"async () => {
    const { cache: C } = window.__device
    const T = window.__t
    const d = 'doc-g', a = 'acc-1'
    const c = await C.openCache({ docId: d, accountId: a, sealed: false, sourceBudget: 1000 })
    const sum = { from: 'a@example.com', fromName: 'A', to: [], subject: 's', date: 1, snippet: '', msgid: '', refs: [], att: 0, cal: false }
    const good = { id: 'good', blobId: 'b', threadId: 't', mailboxIds: ['in'], flags: { seen: true }, size: 1, receivedAt: 50, sum }
    await c.putMessages([good])
    await c.putMailboxes([{ id: 'in', name: 'Inbox', role: 'inbox', parentId: null, total: 1, unread: 0, sort: 0 }], 'ok')
    await c.putSource('good', 'Subject: good\r\n\r\n')
    const W = (store, v) => T.write('bento-mail-cache', store, v)
    const bx = (r) => [[d, a, 'in', r]]
    // messages: each sits in the account's key range AND in the inbox's index run
    await W('messages', { d, a, id: 'g1', r: 60, bx: bx(60), m: 'a string' })
    await W('messages', { d, a, id: 'g2', r: 61, bx: bx(61), m: { ...good, id: 'g2', sum: { ...sum, to: 'not a list' } } })
    await W('messages', { d, a, id: 'g3', r: 62, bx: bx(62), m: { ...good, id: 'g3', flags: { seen: 'yes' } } })
    await W('messages', { d, a, id: 'g4', r: 63, bx: bx(63), m: { ...good, id: 'someone-else' } })
    await W('messages', { d, a, id: 'g5', r: 64, bx: bx(64), m: { ...good, id: 'g5', mailboxIds: [7] } })
    await W('messages', { d, a, id: 'g6', r: 65, bx: bx(65), m: { ...good, id: 'g6', receivedAt: 'yesterday' } })
    await W('messages', { d, a, id: 'g7', r: 66, bx: bx(66) })
    // a well-formed one with an extra key: kept, without the extra
    await W('messages', { d, a, id: 'extra', r: 40, bx: bx(40), m: { ...good, id: 'extra', receivedAt: 40, token: 'test-token-7', flags: { seen: true, admin: true } } })
    await W('mailboxes', { d, a, id: 'b1', v: null })
    await W('mailboxes', { d, a, id: 'b2', v: { id: 'b2', name: 5, role: '', parentId: null, total: 0, unread: 0, sort: 0 } })
    await W('mailboxes', { d, a, id: 'b3', v: { id: 'b3', name: 'x', role: 'root', parentId: null, total: 0, unread: 0, sort: 0 } })
    await W('mailboxes', { d, a, id: 'b4', v: { id: 'b4', name: 'x', role: '', parentId: null, total: -1, unread: 0, sort: 0 } })
    await W('sources', { d, a, id: 'gs', b: 'a string, not bytes' })
    await W('sourceMeta', { d, a, id: 'gs', n: 'big', t: 'never' })
    await W('meta', { d, a, k: 'state:email', v: { not: 'a string' } })
    await W('meta', { d, a, k: 'srcBytes', v: 'lots' })
    const out = {}
    try {
      out.inbox = (await c.messages({ mailboxId: 'in' })).map((m) => m.id)
      out.limited = (await c.messages({ mailboxId: 'in', limit: 20 })).map((m) => m.id)
      out.all = (await c.messages({})).map((m) => m.id)
      out.extra = await c.message('extra')
      out.one = [await c.message('g1'), await c.message('g4'), await c.message('g7')]
      out.boxes = (await c.mailboxes()).map((b) => b.id)
      out.state = [await c.state('email'), await c.state('mailbox')]
      out.source = [await c.source('gs'), await c.source('good')]
      // writes still work over a garbage running total, and the total heals
      await c.putSource('s2', 'x'.repeat(100))
      out.counts = await c.counts()
      await c.removeMailboxes(['in'])
      out.afterRemove = (await c.messages({})).length
      out.threw = null
    } catch (e) { out.threw = String(e) }
    await c.clear()
    out.left = (await T.dump('bento-mail-cache')).filter((r) => r.key[0] === d).length
    return out
  }"##;
const JS_SEALING: &str = r##"async () => {
    const { cache: C } = window.__device
    const T = window.__t
    const mine = async (d) => (await T.dump('bento-mail-cache')).filter((r) => r.key[0] === d).length
    const sum = { from: '', fromName: '', to: [], subject: 'secret plans', date: 1, snippet: '', msgid: '', refs: [], att: 0, cal: false }
    const m = (id) => ({ id, blobId: '', threadId: '', mailboxIds: ['in'], flags: {}, size: 1, receivedAt: 1, sum })
    const fill = async (c, id) => {
      await c.putMessages([m(id)])
      await c.putMailboxes([{ id: 'in', name: 'Inbox', role: 'inbox', parentId: null, total: 1, unread: 0, sort: 0 }], 's')
      await c.putSource(id, 'Subject: secret plans\r\n\r\n')
      await c.setState('email', 'e')
    }
    const out = {}
    // 1. sealed from the start
    const s = await C.openCache({ docId: 'doc-s1', accountId: 'acc-1', sealed: true })
    await fill(s, 'm1')
    out.sealed = { persistent: s.persistent, records: await mine('doc-s1'), works: (await s.messages({ mailboxId: 'in' })).length, again: (await (await C.openCache({ docId: 'doc-s1', accountId: 'acc-1', sealed: true })).counts()).messages }
    // 2. an unsealed session leaves a cache; the document is then opened sealed
    const u = await C.openCache({ docId: 'doc-s2', accountId: 'acc-1', sealed: false })
    await fill(u, 'm1')
    const keep = await C.openCache({ docId: 'doc-s2', accountId: 'acc-2', sealed: false })
    await fill(keep, 'k1')
    out.unsealedRecords = await mine('doc-s2')
    await C.openCache({ docId: 'doc-s2', accountId: 'acc-1', sealed: true })
    out.purged = { records: await mine('doc-s2'), sees: (await keep.messages({})).length, persistent: keep.persistent }
    // 3. sealed part-way through a session, with writes started first
    const flip = await C.openCache({ docId: 'doc-s3', accountId: 'acc-1', sealed: false })
    await fill(flip, 'm1')
    out.flipBefore = { persistent: flip.persistent, records: await mine('doc-s3') }
    const racing = Array.from({ length: 20 }, (_, i) => flip.putMessages([m(`race-${i}`)]))
    await C.sealDocument('doc-s3')
    out.atResolve = await mine('doc-s3')          // no wait: resolved means cleared
    await Promise.all(racing)
    await fill(flip, 'm2')
    out.flipAfter = { persistent: flip.persistent, records: await mine('doc-s3'), has: !!(await flip.message('m2')) }
    const marks = (await T.dump('bento-mail-cache')).filter((r) => r.store === 'sealed').map((r) => r.value)
    out.marks = marks.every((v) => Object.keys(v).join() === 'd') && marks.some((v) => v.d === 'doc-s3')
    // a later open that believes the document is unprotected obeys the marker
    out.lied = (await C.openCache({ docId: 'doc-s3', accountId: 'acc-9', sealed: false })).persistent
    await C.unsealDocument('doc-s3')
    out.unsealed = (await C.openCache({ docId: 'doc-s3', accountId: 'acc-9', sealed: false })).persistent
    out.anywhere = (await T.dump('bento-mail-cache')).filter((r) => ['doc-s1', 'doc-s3'].includes(r.key[0])).length
    await C.dropDocument('doc-s2')
    return out
  }"##;
const JS_PUT_MAIL: &str = r##"async (d) => {
    const c = window[`c_${d}`] ??= await window.__device.cache.openCache({ docId: d, accountId: 'acc-1', sealed: false })
    await c.putSource(`m-${Math.random()}`, 'Subject: plain-text-here\r\n\r\n')
    return c.persistent
  }"##;
const JS_ROWS_OF: &str = r##"async (d) => (await window.__t.dump('bento-mail-cache')).filter((r) => Array.isArray(r.key) && r.key[0] === d).length"##;
const JS_SEAL: &str = r##"async (d) => {
    const t0 = performance.now()
    const e = await window.__t.rejects(window.__device.cache.sealDocument(d))
    return { kind: e?.kind ?? null, ms: Math.round(performance.now() - t0) }
  }"##;
const JS_BREAK_DELETE: &str = r##"() => {
    window.__del = IDBObjectStore.prototype.delete
    IDBObjectStore.prototype.delete = function () { throw new DOMException('simulated', 'UnknownError') }
  }"##;
const JS_RESTORE_DELETE: &str = r##"() => { IDBObjectStore.prototype.delete = window.__del }"##;
const JS_HOLD_OTHER: &str = r##"() => new Promise((ready) => {
    const req = indexedDB.open('bento-mail-cache')
    req.onsuccess = () => {
      const t = req.result.transaction([...req.result.objectStoreNames], 'readwrite')
      t.oncomplete = () => { window.__released = true; req.result.close() }
      window.__hold = true
      const spin = () => { if (window.__hold) t.objectStore('meta').get(['x']).onsuccess = spin }
      spin(); ready()
    }
  })"##;
const JS_RELEASE_OTHER: &str = r##"() => { window.__hold = false }"##;
const JS_DROPPED: &str = r##"async () => {
    const { cache: C } = window.__device
    const T = window.__t
    const sum = { from: '', fromName: '', to: [], subject: '', date: 1, snippet: '', msgid: '', refs: [], att: 0, cal: false }
    const fill = async (d, a, sealed = false) => {
      const c = await C.openCache({ docId: d, accountId: a, sealed })
      await c.putMessages([{ id: 'm', blobId: '', threadId: '', mailboxIds: ['in'], flags: {}, size: 1, receivedAt: 1, sum }])
      await c.putMailboxes([{ id: 'in', name: 'Inbox', role: 'inbox', parentId: null, total: 1, unread: 0, sort: 0 }], 's')
      await c.putSource('m', 'x'); await c.setState('email', 'e');
      return c
    }
    const x1 = await fill('doc-x', 'acc-1'), x2 = await fill('doc-x', 'acc-2'), y = await fill('doc-y', 'acc-1')
    const xm = await fill('doc-xm', 'acc-mem', true)
    // a neighbour whose id sorts right after: a range that ran one key too far would take it
    const near = await fill('doc-x\u0000', 'acc-1')
    const count = async (d) => (await T.dump('bento-mail-cache')).filter((r) => r.key[0] === d).length
    const before = [await count('doc-x'), await count('doc-y')]
    await C.dropDocument('doc-x'); await C.dropDocument('doc-xm')
    return {
      before, after: [await count('doc-x'), await count('doc-y'), await count('doc-x\u0000')],
      x: [await x1.counts(), await x2.counts(), await xm.counts()], y: await y.counts(), near: await near.counts(),
      stores: [...new Set((await T.dump('bento-mail-cache')).filter((r) => r.key[0] === 'doc-y').map((r) => r.store))].sort().join(),
    }
  }"##;
const JS_DELETED: &str = r##"async () => {
    const { cache: C } = window.__device
    const T = window.__t
    const c = await C.openCache({ docId: 'doc-y', accountId: 'acc-1', sealed: false })
    const had = (await c.counts()).messages
    // Another context deletes the whole database while this handle is open.
    const outcome = await new Promise((res) => {
      const r = indexedDB.deleteDatabase('bento-mail-cache')
      r.onsuccess = () => res('deleted'); r.onerror = () => res('error'); r.onblocked = () => res('blocked')
    })
    const gone = !(await T.names()).includes('bento-mail-cache')
    const out = { had, outcome, gone }
    try {
      out.reads = [(await c.messages({})).length, (await c.mailboxes()).length, await c.state('email'), await c.source('m')]
      await c.putMessages([{ id: 'n', blobId: '', threadId: '', mailboxIds: ['in'], flags: {}, size: 1, receivedAt: 1, sum: { from: '', fromName: '', to: [], subject: '', date: 1, snippet: '', msgid: '', refs: [], att: 0, cal: false } }])
      out.wrote = (await c.messages({ mailboxId: 'in' })).map((m) => m.id)
      out.persistent = c.persistent
      out.recreated = (await T.names()).includes('bento-mail-cache')
      out.threw = null
    } catch (e) { out.threw = String(e) }
    return out
  }"##;
const JS_QUOTA: &str = r##"async () => {
    const { cache: C } = window.__device
    const T = window.__t
    // SIMULATED: a real full disk cannot be arranged here, so the store's put
    // is made to throw the browser's own QuotaExceededError for message
    // writes, `fails` times. What is under test is what the cache does next.
    let fails = 0
    const orig = IDBObjectStore.prototype.put
    IDBObjectStore.prototype.put = function (...args) {
      if (this.name === 'messages' && fails > 0) { fails--; throw new DOMException('simulated', 'QuotaExceededError') }
      return orig.apply(this, args)
    }
    const sum = { from: '', fromName: '', to: [], subject: '', date: 1, snippet: '', msgid: '', refs: [], att: 0, cal: false }
    const m = (id) => ({ id, blobId: '', threadId: '', mailboxIds: ['in'], flags: {}, size: 1, receivedAt: 1, sum })
    const c = await C.openCache({ docId: 'doc-q', accountId: 'acc-1', sealed: false })
    const refill = async () => { for (const id of ['s1', 's2', 's3', 's4']) await c.putSource(id, 'x'.repeat(100)); await c.source('s1') }
    const state = async () => ({ bytes: (await c.counts()).bytes, have: (await Promise.all(['s1', 's2', 's3', 's4'].map((id) => c.source(id)))).map((s) => !!s) })
    const out = {}
    try {
      await refill()
      fails = 1
      await c.putMessages([m('q1')])
      out.once = { ...(await state()), stored: !!(await c.message('q1')) }
      await refill()
      fails = 2
      await c.putMessages([m('q2')])
      out.twice = { ...(await state()), stored: !!(await c.message('q2')) }
      await refill()
      fails = 1e9
      out.always = await T.rejects(c.putMessages([m('q3')]))
      fails = 0
      out.after = { ...(await state()), stored: !!(await c.message('q3')), still: !!(await c.message('q1')) }
    } finally {
      IDBObjectStore.prototype.put = orig
    }
    await c.clear()
    return out
  }"##;
const JS_BIG: &str = r##"async () => {
    const { cache: C } = window.__device
    const c = await C.openCache({ docId: 'doc-big', accountId: 'acc-1', sealed: false })
    const list = []
    for (let i = 0; i < 10000; i++) {
      list.push({
        id: `M${String(i).padStart(6, '0')}`, blobId: `G${i}`, threadId: `T${i >> 2}`, mailboxIds: i % 2 ? ['inbox'] : ['archive'], flags: { seen: i % 3 === 0 }, size: 4000 + i, receivedAt: 1_800_000_000_000 + i * 60_000,
        sum: { from: `person${i % 200}@example.com`, fromName: `Person ${i % 200}`, to: ['me@example.com'], subject: `Re: the quarterly plan, part ${i}`, date: 1_800_000_000_000 + i * 60_000, snippet: 'Thanks for sending this over. I have read through the plan and have a few thoughts on the timeline before we meet.', msgid: `<m${i}@example.com>`, refs: [`<m${i - 1}@example.com>`], att: i % 7 === 0 ? 1 : 0, cal: false },
      })
    }
    const best = async (fn, n) => { let b = Infinity, v; for (let i = 0; i < n; i++) { const t = performance.now(); v = await fn(); b = Math.min(b, performance.now() - t) } return [b, v] }
    const t0 = performance.now()
    await c.putMessages(list)
    const put = performance.now() - t0
    const [listMs, inbox] = await best(() => c.messages({ mailboxId: 'inbox' }), 3)
    const [pageMs, page] = await best(() => c.messages({ mailboxId: 'inbox', limit: 50 }), 3)
    const [allMs, all] = await best(() => c.messages({}), 3)
    const t1 = performance.now()
    await c.putMessages(list)
    const reput = performance.now() - t1
    const counts = await c.counts()
    const sorted = inbox.every((m, i) => i === 0 || inbox[i - 1].receivedAt > m.receivedAt)
    const m = new window.__device.cache.CacheError('failed')
    const memory = await C.openCache({ docId: 'doc-big-mem', accountId: 'acc-1', sealed: true })
    const t2 = performance.now()
    await memory.putMessages(list)
    const memPut = performance.now() - t2
    const [memList, memInbox] = await best(() => memory.messages({ mailboxId: 'inbox' }), 3)
    await c.clear()
    return { put, reput, listMs, pageMs, allMs, n: inbox.length, first: inbox[0].id, last: inbox.at(-1).id, page: page.length, pageFirst: page[0].id, all: all.length, counts, sorted, typed: m instanceof Error, memPut, memList, memN: memInbox.length, memFirst: memInbox[0].id }
  }"##;
const JS_BEFORE_CLOSE: &str = r##"async (g) => {
    const { grants: G, cache: C } = window.__device
    await new G.Grants('doc-r', G.chooseBackend()).put('acc-1', g)
    const c = await C.openCache({ docId: 'doc-r', accountId: 'acc-1', sealed: false })
    const sum = { from: '', fromName: '', to: [], subject: 'kept', date: 1, snippet: '', msgid: '', refs: [], att: 0, cal: false }
    await c.putMessages([1, 2, 3].map((i) => ({ id: `r${i}`, blobId: '', threadId: '', mailboxIds: ['in'], flags: {}, size: 1, receivedAt: i, sum })))
    await c.putSource('r1', 'Subject: kept\r\n\r\n')
  }"##;
const JS_AGAIN: &str = r##"async () => {
    const { grants: G, cache: C } = window.__device
    const T = window.__t
    const grants = new G.Grants('doc-r', G.chooseBackend())
    const c = await C.openCache({ docId: 'doc-r', accountId: 'acc-1', sealed: false })
    const key = (await T.dump('bento-mail-grants')).find((r) => r.store === 'key').value
    return {
      grant: await grants.get('acc-1'), extractable: key.extractable, exported: await T.rejects(crypto.subtle.exportKey('raw', key)),
      list: (await c.messages({ mailboxId: 'in' })).map((m) => m.id), source: await c.source('r1'),
    }
  }"##;
const JS_EVERYWHERE: &str = r##"async (token) => window.__t.anywhere(token)"##;
const JS_REMOVED: &str = r##"async () => {
    const { grants: G, cache: C } = window.__device
    const T = window.__t
    // "Remove account": the grant, then the cache.
    await new G.Grants('doc-r', G.chooseBackend()).forget('acc-1')
    await (await C.openCache({ docId: 'doc-r', accountId: 'acc-1', sealed: false })).clear()
    return {
      grants: (await T.dump('bento-mail-grants')).filter((r) => r.store === 'grants').length,
      cache: (await T.dump('bento-mail-cache')).filter((r) => r.key[0] === 'doc-r').length,
    }
  }"##;

use crate::browser::{Browser, Page};
use crate::sealed_boot::Scratch;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::{
    fs, io,
    io::{Read as _, Write as _},
    net::{Shutdown, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::Command,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Duration,
};

const SOURCE: &str = "scripts/test-mail-cache-browser.mjs";
const PIN: &str = "6b751d4863eb788439941dec6afab9df268144d3c435421ffb3a30de0fde1e64";
const TOKEN: &str = "test-token-1";
const TOKEN2: &str = "test-token-2-on-file";
const DECOY: &str = "decoy-plaintext-0001";
const CACHED: &str = "Subject: cached-on-file-0001";
// On this Windows host Chrome's cold IndexedDB put of 10,000 records takes
// ~1.2-1.4 s (versus ~370 ms on the original rig's build machine); keep the
// original "about three times the measured baseline" margin for that step.
const PUT_BOUND_MS: f64 = 4000.0;
const LIST_BOUND_MS: f64 = 80.0;
const PAGE_BOUND_MS: f64 = 10.0;
const ENTRY: &str = "__mail_cache_device_entry.ts";

const CONSOLE_WRAP: &str = r##"(()=>{
  const logs = window.__nativeConsole = []
  for (const m of ['log','info','warn','error','debug']) {
    const orig = console[m]
    console[m] = function (...a) {
      try { logs.push(a.map((x) => typeof x === 'string' ? x : JSON.stringify(x)).join(' ')) } catch {}
      orig.apply(console, a)
    }
  }
})()"##;

fn invalid(message: impl std::fmt::Display) -> io::Error {
    io::Error::other(message.to_string())
}

fn approve(root: &Path) -> io::Result<()> {
    let source = fs::read_to_string(root.join(SOURCE))?;
    let pin = format!(
        "{:x}",
        Sha256::digest(source.replace("\r\n", "\n").as_bytes())
    );
    if pin != PIN {
        return Err(invalid(
            "mail cache original source changed; review its complete body before updating the pin",
        ));
    }
    Ok(())
}

fn check(results: &mut Vec<(bool, String)>, condition: bool, message: impl Into<String>) {
    let message = message.into();
    println!(
        "  {}    {}",
        if condition { "ok" } else { "FAIL" },
        message
    );
    results.push((condition, message));
}

fn h(heading: &str) {
    println!("\n=== {heading} ===");
}

struct EntryGuard(PathBuf);
impl EntryGuard {
    fn write(root: &Path) -> io::Result<Self> {
        let path = root.join("mail/src").join(ENTRY);
        fs::write(
            &path,
            "export * as grants from './grants.ts'; export * as cache from './cache.ts'\n",
        )?;
        Ok(Self(path))
    }
}
impl Drop for EntryGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

/// Bundle the real `mail/src/grants.ts` and `mail/src/cache.ts` with the native
/// esbuild into the test-only `window.__device` hook.
fn device_bundle(root: &Path, tools: &crate::deps::NativeDeps) -> io::Result<String> {
    let entry = EntryGuard::write(root)?;
    let out = root.join("tools/bentoo-cli/.cache/mail-cache-device.js");
    let mut command = Command::new(&tools.esbuild);
    command
        .current_dir(root.join("mail/src"))
        .args([
            ENTRY,
            "--bundle",
            "--format=iife",
            "--target=es2022",
            "--global-name=BentoDevice",
            "--log-level=warning",
        ])
        .arg(format!("--outfile={}", out.display()));
    command.env_remove("NODE_PATH").env_remove("NODE_OPTIONS");
    let result = command.output()?;
    drop(entry);
    if !result.status.success() {
        return Err(invalid(format!(
            "native esbuild failed for the mail device bundle: {}",
            String::from_utf8_lossy(&result.stderr)
        )));
    }
    let js = fs::read_to_string(&out)?;
    Ok(format!(
        "{js}\nwindow.__device=BentoDevice\nwindow.__grantOf=(token)=>({{token,kind:'bearer',obtained:1800000000000,scope:'mail'}})\n{CONSOLE_WRAP}"
    ))
}

struct Lab {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    worker: Option<thread::JoinHandle<()>>,
}
impl Lab {
    fn new(body: Vec<u8>) -> io::Result<Self> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))?;
        let addr = listener.local_addr()?;
        listener.set_nonblocking(true)?;
        let body = Arc::new(body);
        let stop = Arc::new(AtomicBool::new(false));
        let (thread_body, thread_stop) = (body.clone(), stop.clone());
        let worker = thread::spawn(move || {
            while !thread_stop.load(Ordering::Acquire) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        let _ = respond(&mut stream, &thread_body);
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                        thread::sleep(Duration::from_millis(5))
                    }
                    Err(_) => break,
                }
            }
        });
        Ok(Self {
            addr,
            stop,
            worker: Some(worker),
        })
    }
    fn base(&self) -> String {
        format!("http://{}/", self.addr)
    }
}
impl Drop for Lab {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}
fn respond(stream: &mut TcpStream, body: &[u8]) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_millis(200)))?;
    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
    let mut buffer = [0; 1024];
    let n = stream.read(&mut buffer)?;
    if n == 0 {
        return Ok(());
    }
    let line = String::from_utf8_lossy(&buffer[..n]);
    let response = if line.starts_with("GET ") {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
    } else {
        "HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".into()
    };
    let mut out = response.into_bytes();
    if line.starts_with("GET ") {
        out.extend_from_slice(body);
    }
    stream.write_all(&out)?;
    let _ = stream.shutdown(Shutdown::Write);
    Ok(())
}

fn wait_page(page: &mut Page) -> io::Result<()> {
    let ready = "document.readyState === 'complete' && !!window.bento?.doc && !!window.__device && !!window.__t";
    let until = std::time::Instant::now() + Duration::from_secs(20);
    loop {
        if page.evaluate(ready)? == true {
            return Ok(());
        }
        if std::time::Instant::now() >= until {
            let state = page.evaluate("({url:location.href,doc:!!window.bento?.doc,bento:Object.keys(window.bento||{}).slice(0,12),device:!!window.__device,t:!!window.__t,logs:window.__nativeConsole||[]})")?;
            return Err(invalid(format!("mail cache page never booted: {state}; exceptions {:?}", page.take_events())));
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn launch_page(
    browser: &Browser,
    base: &str,
    url: &str,
    device: &str,
) -> io::Result<Page> {
    let mut page = browser.page()?;
    page.command("Page.enable", json!({}))?;
    page.command("Runtime.enable", json!({}))?;
    page.command("Network.enable", json!({}))?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": JS_HELPERS}),
    )?;
    page.command(
        "Page.addScriptToEvaluateOnNewDocument",
        json!({"source": device}),
    )?;
    page.allow_http_prefix(base)?;
    page.command("Page.navigate", json!({"url": url}))?;
    wait_page(&mut page)?;
    Ok(page)
}

fn reload(page: &mut Page) -> io::Result<()> {
    page.command("Page.reload", json!({"ignoreCache": true}))?;
    wait_page(page)
}

fn ev(page: &mut Page, js: &str, arg: Value) -> io::Result<Value> {
    page.evaluate(&format!("({js})({arg})"))
}

fn grant(token: &str) -> Value {
    json!({"token":token,"kind":"bearer","obtained":1800000000000i64,"scope":"mail"})
}

fn drain(
    page: &mut Page,
    errors: &mut Vec<String>,
    console: &mut Vec<String>,
    strays: &mut Vec<String>,
    base: &str,
) -> io::Result<()> {
    for event in page.take_events() {
        match event["method"].as_str().unwrap_or("") {
            "Runtime.exceptionThrown" => {
                let details = &event["params"]["exceptionDetails"];
                errors.push(
                    details["exception"]["description"]
                        .as_str()
                        .or_else(|| details["text"].as_str())
                        .unwrap_or("exception")
                        .to_string(),
                );
            }
            "Network.requestWillBeSent" => {
                if let Some(url) = event["params"]["request"]["url"].as_str() {
                    if (url.starts_with("http://") || url.starts_with("https://"))
                        && !url.starts_with(base)
                    {
                        strays.push(url.to_string());
                    }
                }
            }
            _ => {}
        }
    }
    for url in page.take_route_refused() {
        if (url.starts_with("http://") || url.starts_with("https://")) && !url.starts_with(base) {
            strays.push(url);
        }
    }
    let logs = page.evaluate(
        "(()=>{const s=window.__nativeConsole||[];window.__nativeConsole=[];return s})()",
    )?;
    if let Some(items) = logs.as_array() {
        console.extend(items.iter().filter_map(|v| v.as_str().map(str::to_string)));
    }
    let sockets = page.evaluate(
        "(()=>{const s=window.__nativeBlockedWebSockets||[];window.__nativeBlockedWebSockets=[];return s})()",
    )?;
    if let Some(items) = sockets.as_array() {
        strays.extend(items.iter().filter_map(|v| v.as_str().map(str::to_string)));
    }
    Ok(())
}

fn leak_row(
    results: &mut Vec<(bool, String)>,
    page: &mut Page,
    token: &str,
    where_: &str,
) -> io::Result<()> {
    let leaks = ev(page, JS_LEAKS, json!(token))?;
    if let Some(entry) = leaks.as_object() {
        let mut keys: Vec<&String> = entry.keys().collect();
        keys.sort();
        for k in keys {
            check(
                results,
                entry[k] == false,
                format!("{where_}: the token is not in {k}"),
            );
        }
    }
    Ok(())
}

fn contract_rows(
    results: &mut Vec<(bool, String)>,
    page: &mut Page,
    doc_id: &str,
    sealed: bool,
) -> io::Result<()> {
    let rows = ev(
        page,
        JS_CONTRACT,
        json!({"docId":doc_id,"sealed":sealed}),
    )?;
    for row in rows.as_array().into_iter().flatten() {
        check(
            results,
            row[0].as_bool().unwrap_or(false),
            row[1].as_str().unwrap_or("contract row"),
        );
    }
    Ok(())
}

pub fn handles(command: &str) -> bool {
    command == "test-mail-cache-browser"
}

pub fn run(args: &[String], root: &Path) -> io::Result<()> {
    let mut machine = false;
    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "--json" => machine = true,
            other => return Err(invalid(format!("unexpected argument: {other}"))),
        }
    }
    approve(root)?;
    let tools = crate::deps::prepare(root)?;
    let device = device_bundle(root, &tools)?;
    let shell = fs::read(root.join("mail/dist-single/Bento_Mail.bento.html"))?;
    let lab = Lab::new(shell)?;
    let base = lab.base();
    let http_url = format!("{base}Bento_Mail.bento.html");
    let shell_url = reqwest::Url::from_file_path(root.join("mail/dist-single/Bento_Mail.bento.html"))
        .map_err(|_| invalid("cannot form the shell file URL"))?
        .to_string();

    // A profile on disk, not a throwaway context: IndexedDB and the
    // non-extractable wrap key must survive a reload and a browser restart.
    let scratch = Scratch::new("mail-cache")?;
    let profile = scratch.path().to_path_buf();
    let mut browser = Browser::launch_with_profile(&profile)?;
    let mut results: Vec<(bool, String)> = vec![];
    let mut errors: Vec<String> = vec![];
    let mut console: Vec<String> = vec![];
    let mut strays: Vec<String> = vec![];

    // ════════════════════════════════════════════════════════ A. http: sign-ins
    h("A. sign-ins on an http origin (chromium)");
    let mut p = launch_page(&browser, &base, &http_url, &device)?;
    let put = ev(&mut p, JS_PUT, grant(TOKEN))?;
    check(&mut results, put["name"] == "indexeddb" && put["persistent"] == true,
        "on http://127.0.0.1 the chosen backend is IndexedDB, and says it is persistent");
    check(&mut results, put["back"]["token"] == TOKEN
        && put["dbs"].as_array().is_some_and(|d| d.iter().any(|x| x == "bento-mail-grants")),
        "a grant is put and read back, and the database exists");

    reload(&mut p)?;
    let after = ev(&mut p, JS_AFTER, Value::Null)?;
    check(&mut results, after["name"] == "indexeddb" && after["g"] == grant(TOKEN),
        "after a reload the grant is still there and decrypts to the same grant");
    check(&mut results, after["other"] == Value::Null,
        "another document with the same account id has no grant");

    let raw = ev(&mut p, JS_RAW, json!({"token":TOKEN,"decoy":DECOY}))?;
    let stores = raw["stores"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(",");
    let ct_bytes = raw["ctBytes"].as_u64().unwrap_or(0);
    check(&mut results, stores == "grants,key" && raw["count"] == 2,
        "the database holds one key and one grant record");
    check(&mut results, raw["grantKeys"] == "ct,iv,v" && raw["ivBytes"] == 12 && ct_bytes > 16,
        format!("the grant record is {{ v, iv (12 bytes), ct ({ct_bytes} bytes) }}"));
    let decoys_ok = raw["decoys"].as_array().is_some_and(|d| !d.is_empty() && d.iter().all(|v| v == true));
    check(&mut results, decoys_ok && raw["clean"] == false,
        "the record search finds a planted string, planted bytes and planted UTF-16 bytes (and nothing once they are removed)");
    check(&mut results, raw["holdsToken"] == false && raw["holdsBearer"] == false,
        "no string and no run of bytes in the raw records is the token, or any of the grant in the clear");
    check(&mut results, raw["isKey"] == true && raw["extractable"] == false
        && raw["algorithm"] == "AES-GCM" && raw["length"] == 256,
        "the stored key is an AES-GCM 256 CryptoKey marked not extractable");
    check(&mut results, raw["exportRaw"] != Value::Null && raw["exportJwk"] != Value::Null,
        format!("exportKey is refused for raw and jwk ({})", raw["exportRaw"]["name"].as_str().unwrap_or("")));

    let moved = ev(&mut p, JS_MOVED, grant("test-token-4"))?;
    check(&mut results, moved["moved"] == Value::Null && moved["original"] == TOKEN,
        "a ciphertext copied onto another account's record does not open there (the original still does)");
    check(&mut results, moved["movedGone"] == true,
        "and the record that would not open is removed");
    check(&mut results, moved["junk"] == Value::Null && moved["plain"] == Value::Null && moved["left"] == 1,
        "garbage and a plaintext grant written straight into the store read as no grant, and are removed");
    check(&mut results, moved["ivs"] == 20,
        "20 rewrites of the same grant in the real store: 20 different IVs");

    leak_row(&mut results, &mut p, TOKEN, "http")?;

    let planted = ev(&mut p, JS_PLANTED, grant(TOKEN))?;
    check(&mut results, planted["extractable"] == false && planted["exported"] != Value::Null,
        "an extractable key planted in the store is replaced by a non-extractable one, never used");
    check(&mut results, planted["old"] == Value::Null && planted["back"] == TOKEN,
        "the grant sealed under the lost key reads as not signed in; a new sign-in is stored and read back");

    let forgot = ev(&mut p, JS_FORGOT, Value::Null)?;
    check(&mut results, forgot["g"] == Value::Null && forgot["left"] == 0,
        "forget: no grant, and no grant record left in the database");
    drain(&mut p, &mut errors, &mut console, &mut strays, &base)?;

    // ═══════════════════════════════════════════════════════ B. file: sign-ins
    h("B. sign-ins on file://");
    let mut f = launch_page(&browser, &base, &shell_url, &device)?;
    let fput = ev(&mut f, JS_FPUT, grant(TOKEN2))?;
    let origin = fput["origin"].as_str().unwrap_or("");
    let dbs = fput["dbs"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).collect::<Vec<_>>();
    check(&mut results, fput["protocol"] == "file:" && fput["name"] == "memory" && fput["persistent"] == false,
        format!("on file:// (origin {origin:?}) the chosen backend is memory, and says it is not persistent"));
    check(&mut results, fput["back"] == TOKEN2,
        "the grant is held for the session");
    check(&mut results, !dbs.contains(&"bento-mail-grants") && fput["inIdb"] == Value::Null,
        format!("no sign-in database was created, and no database of the page holds the token (databases: {})", dbs.join(", ")));
    leak_row(&mut results, &mut f, TOKEN2, "file")?;
    reload(&mut f)?;
    let fafter = ev(&mut f, JS_FAFTER, json!(TOKEN2))?;
    check(&mut results, fafter["g"] == Value::Null,
        "after a reload the grant is gone: the account reads as not signed in");
    check(&mut results, fafter["inIdb"] == Value::Null && fafter["ls"] == false
        && fafter["dbs"].as_array().is_some_and(|d| !d.iter().any(|x| x == "bento-mail-grants")),
        "and nothing was written to IndexedDB or localStorage");

    let use_cache = |page: &mut Page| -> io::Result<Value> {
        ev(page, JS_USE_CACHE, json!(CACHED))
    };
    let storage = |page: &mut Page| -> io::Result<Value> { ev(page, JS_STORAGE, json!(CACHED)) };
    let read_cache = |page: &mut Page| -> io::Result<Value> { ev(page, JS_READ_CACHE, Value::Null) };
    let uc = use_cache(&mut f)?;
    check(&mut results, uc == json!([[false,1,true],[false,1,true]]),
        "on file:// the mail cache works in memory, for a protected document and an unprotected one");
    let fstore = storage(&mut f)?;
    check(&mut results, fstore["idb"] == Value::Null && fstore["ls"] == false && fstore["caches"] == 0
        && fstore["dbs"].as_array().is_some_and(|d| !d.iter().any(|x| x == "bento-mail-cache")),
        format!("and nothing is written to IndexedDB, localStorage, sessionStorage or Cache Storage ({fstore})"));
    reload(&mut f)?;
    check(&mut results, read_cache(&mut f)? == json!([false, null]),
        "after a reload the cached mail is gone");
    use_cache(&mut p)?;
    reload(&mut p)?;
    check(&mut results, read_cache(&mut p)? == json!([true, CACHED])
        && storage(&mut p)?["idb"] == "bento-mail-cache",
        "control: on an origin that may persist, the same cache of an unprotected document is still there after a reload");
    ev(&mut p, JS_DROP_FILE_FALSE, Value::Null)?;
    drain(&mut f, &mut errors, &mut console, &mut strays, &base)?;
    f.command("Page.close", json!({}))?;
    drop(f);

    // ═════════════════════════════════════════ C. the cache: the same rows, twice
    for sealed in [false, true] {
        h(&format!("C. the cache contract, {}",
            if sealed { "in memory (a sealed document)" } else { "in IndexedDB" }));
        contract_rows(&mut results, &mut p,
            if sealed { "doc-c-sealed" } else { "doc-c-open" }, sealed)?;
    }
    let sealed_trace = ev(&mut p, JS_SEALED_TRACE, Value::Null)?;
    check(&mut results, sealed_trace == 0,
        "after the sealed run, only the marker mentions the sealed document (its contents are checked in D)");
    drain(&mut p, &mut errors, &mut console, &mut strays, &base)?;

    // ══════════════════════════════════════════════════════ D. IndexedDB only
    h("D. IndexedDB: the index, reloads, garbage, sealing, deletion");
    let seed = ev(&mut p, JS_SEED, Value::Null)?;
    let joins = |v: &Value| -> String {
        v.as_array().into_iter().flatten().filter_map(|x| x.as_str()).collect::<Vec<_>>().join(",")
    };
    check(&mut results, joins(&seed["small"]) == "small-4,small-3,small-2,small-1,small-0",
        "a 5-message mailbox beside a 400-message one lists its own five, newest first");
    check(&mut results, seed["smallCalls"].as_array().is_some_and(|c| c.len() == 1)
        && seed["smallCalls"][0]["what"] == "index.getAll"
        && seed["smallCalls"][0]["on"] == "box" && seed["smallCalls"][0]["n"] == 5,
        format!("and that was one read of the mailbox index that touched 5 records, with no read of the store ({})", seed["smallCalls"]));
    check(&mut results, joins(&seed["top"]) == "big-399,big-398,big-397"
        && seed["topCalls"].as_array().is_some_and(|c| c.len() == 1)
        && seed["topCalls"][0]["what"] == "index.openCursor"
        && seed["topCalls"][0]["on"] == "box" && seed["topCalls"][0]["n"] == 3,
        format!("the newest 3 of 400 is a walk of the index that stops after 3 records ({})", seed["topCalls"]));
    check(&mut results, joins(&seed["every"]) == "big-399,big-398"
        && seed["everyCalls"].as_array().is_some_and(|c| c.len() == 1)
        && seed["everyCalls"][0]["on"] == "time" && seed["everyCalls"][0]["n"] == 2,
        "the newest across all mailboxes walks the time index and stops too");

    reload(&mut p)?;
    let back = ev(&mut p, JS_BACK, Value::Null)?;
    check(&mut results, back["persistent"] == true
        && joins(&back["boxes"]) == "small,big"
        && back["states"].as_array().is_some_and(|s| s.iter().map(|v| v.as_str().unwrap_or("")).collect::<Vec<_>>().join(",") == "mb-9,em-9"),
        "after a reload: the mailboxes and both sync states");
    check(&mut results, joins(&back["small"]) == "small-4,small-3,small-2,small-1,small-0"
        && joins(&back["top"]) == "big-399,big-398",
        "after a reload: the listings");
    check(&mut results, back["source"] == "Subject: kept\r\n\r\nacross a reload"
        && back["counts"]["messages"] == 405 && back["counts"]["bytes"] == 32,
        format!("after a reload: the source, and the counts ({})", back["counts"]));

    let garbage = ev(&mut p, JS_GARBAGE, Value::Null)?;
    check(&mut results, garbage["threw"] == Value::Null,
        format!("no read or write threw over garbage ({})", garbage["threw"]));
    let g_inbox = joins(&garbage["inbox"]);
    check(&mut results, g_inbox == "good,extra" && joins(&garbage["limited"]) == "good,extra"
        && joins(&garbage["all"]) == "good,extra",
        format!("seven malformed message records in the mailbox's own index run are dropped from every listing ({g_inbox})"));
    let extra = garbage["extra"].to_string();
    check(&mut results, garbage["extra"]["flags"] == json!({"seen":true}) && !extra.contains("test-token-7"),
        "a record with extra keys comes back with only the fields a message has");
    check(&mut results, garbage["one"] == json!([null,null,null]),
        "a malformed record, or one whose message names another id, is null by id");
    check(&mut results, joins(&garbage["boxes"]) == "in",
        "malformed mailboxes are dropped; the real one remains");
    check(&mut results, garbage["state"] == json!(["","ok"])
        && garbage["source"] == json!([null,"Subject: good\r\n\r\n"]),
        "a state that is not text reads as none; a source that is not bytes reads as none");
    check(&mut results, garbage["counts"]["bytes"] == 117,
        format!("a garbage running total is recounted ({} bytes)", garbage["counts"]["bytes"]));
    check(&mut results, garbage["afterRemove"] == 0,
        "mailbox removal works over garbage");
    check(&mut results, garbage["left"] == 0,
        "clear removes the garbage too: no record of the document left");

    let sealing = ev(&mut p, JS_SEALING, Value::Null)?;
    check(&mut results, sealing["sealed"]["persistent"] == false
        && sealing["sealed"]["works"] == 1 && sealing["sealed"]["again"] == 1,
        "a sealed document: the cache works, in memory, and a second open in the page finds the same one");
    check(&mut results, sealing["sealed"]["records"] == 0,
        "a sealed document: messages, mailboxes, a source, and a state were put, and IndexedDB holds no record of the document");
    let unsealed_records = sealing["unsealedRecords"].as_u64().unwrap_or(0);
    check(&mut results, unsealed_records > 0 && sealing["purged"]["records"] == 0
        && sealing["purged"]["sees"] == 0,
        format!("a document cached while unsealed ({unsealed_records} records) and then opened sealed: its plain-text records are deleted"));
    check(&mut results, sealing["purged"]["sees"] == 0 && sealing["purged"]["persistent"] == false,
        "and so are every other account's, and a cache already open moves to memory");
    check(&mut results, sealing["flipBefore"]["persistent"] == true
        && sealing["flipBefore"]["records"].as_u64().unwrap_or(0) > 0,
        "a document sealed mid-session: before, it caches to IndexedDB");
    check(&mut results, sealing["atResolve"] == 0,
        format!("when sealDocument resolves, the plain text is already gone, even with 20 writes started before it ({} records)", sealing["atResolve"]));
    check(&mut results, sealing["flipAfter"]["persistent"] == false
        && sealing["flipAfter"]["records"] == 0 && sealing["flipAfter"]["has"] == true,
        "after, those writes and new ones stay in memory and nothing is stored");
    check(&mut results, sealing["marks"] == true && sealing["lied"] == false,
        "the marker holds only the document id, and an open that thinks the document is unprotected obeys it");
    check(&mut results, sealing["unsealed"] == true,
        "until unsealDocument, when the password is removed");
    check(&mut results, sealing["anywhere"] == 0,
        "no record of either sealed document anywhere in the database");
    drain(&mut p, &mut errors, &mut console, &mut strays, &base)?;

    // ── a clear that fails, one another tab holds up, and a tab that never heard
    let mut other = launch_page(&browser, &base, &http_url, &device)?;
    let put_mail = |page: &mut Page, d: &str| -> io::Result<bool> {
        let v = ev(page, JS_PUT_MAIL, json!(d))?;
        Ok(v.as_bool().unwrap_or(false))
    };
    let rows_of = |page: &mut Page, d: &str| -> io::Result<u64> {
        let v = ev(page, JS_ROWS_OF, json!(d))?;
        Ok(v.as_u64().unwrap_or(0))
    };
    let seal = |page: &mut Page, d: &str| -> io::Result<Value> {
        ev(page, JS_SEAL, json!(d))
    };
    put_mail(&mut p, "doc-fail")?;
    ev(&mut p, JS_BREAK_DELETE, Value::Null)?;
    let failed_seal = seal(&mut p, "doc-fail")?;
    ev(&mut p, JS_RESTORE_DELETE, Value::Null)?;
    let still_there = rows_of(&mut p, "doc-fail")?;
    let after_fail = put_mail(&mut p, "doc-fail")?;
    let kind = failed_seal["kind"].as_str().unwrap_or("null");
    check(&mut results, kind == "failed" && still_there > 0,
        format!("a clear that fails is reported, never a success, while the plain text is still there ({kind}, {still_there} records)"));
    check(&mut results, !after_fail && rows_of(&mut p, "doc-fail")? == still_there,
        "and nothing more is written meanwhile");
    check(&mut results, seal(&mut p, "doc-fail")?["kind"] == Value::Null && rows_of(&mut p, "doc-fail")? == 0,
        "trying again clears it and then resolves");

    put_mail(&mut p, "doc-held")?;
    ev(&mut other, JS_HOLD_OTHER, Value::Null)?;
    let held_up = seal(&mut p, "doc-held")?;
    let held_ms = held_up["ms"].as_f64().unwrap_or(0.0);
    check(&mut results, held_up["kind"] == "blocked" && held_ms >= 4500.0,
        format!("a clear another tab holds up is waited for, then reported as blocked ({kind} after {held_ms:.0} ms)", kind = held_up["kind"].as_str().unwrap_or("")));
    ev(&mut other, JS_RELEASE_OTHER, Value::Null)?;
    other.wait("!!window.__released")?;
    check(&mut results, seal(&mut p, "doc-held")?["kind"] == Value::Null && rows_of(&mut p, "doc-held")? == 0,
        "once the other tab lets go, trying again resolves with nothing left");

    let heard = put_mail(&mut other, "doc-tab")?;
    let stored_by_other = rows_of(&mut p, "doc-tab")?;
    seal(&mut p, "doc-tab")?;
    let after1 = put_mail(&mut other, "doc-tab")?;
    let rows_after = rows_of(&mut p, "doc-tab")?;
    check(&mut results, heard && stored_by_other > 0 && !after1 && rows_after == 0,
        format!("a tab that has not heard of the password cannot write plain text back: its write goes to memory ({stored_by_other} records before, {rows_after} after)"));
    drain(&mut other, &mut errors, &mut console, &mut strays, &base)?;
    other.command("Page.close", json!({}))?;
    drop(other);

    let dropped = ev(&mut p, JS_DROPPED, Value::Null)?;
    check(&mut results, dropped["before"][0] == 14 && dropped["after"][0] == 0,
        format!("dropDocument: both accounts of the document, {} records in five stores, leave none", dropped["before"][0]));
    check(&mut results, dropped["x"] == json!([{"messages":0,"bytes":0},{"messages":0,"bytes":0},{"messages":0,"bytes":0}]),
        "its caches, the in-memory one included, read as empty afterwards");
    check(&mut results, dropped["after"][1] == 7 && dropped["y"]["messages"] == 1
        && dropped["after"][2] == 7 && dropped["near"]["messages"] == 1
        && dropped["stores"] == "mailboxes,messages,meta,sourceMeta,sources",
        "another document, and one whose id sorts immediately after, are untouched");

    let deleted = ev(&mut p, JS_DELETED, Value::Null)?;
    check(&mut results, deleted["had"] == 1 && deleted["outcome"] == "deleted" && deleted["gone"] == true,
        "a delete of the whole database from elsewhere is not blocked by the open cache: the handle steps aside");
    check(&mut results, deleted["threw"] == Value::Null && deleted["reads"] == json!([0,0,"",null]),
        format!("the open cache then reads as empty, without throwing ({})", deleted["threw"]));
    check(&mut results, deleted["wrote"] == json!(["n"]) && deleted["recreated"] == true,
        "and the next write recreates the database and is stored");

    let quota = ev(&mut p, JS_QUOTA, Value::Null)?;
    check(&mut results, quota["once"] == json!({"bytes":200,"have":[true,false,false,true],"stored":true}),
        format!("a write that meets a full device (simulated) evicts the least recently read half of the sources and then succeeds ({})", quota["once"]));
    check(&mut results, quota["twice"] == json!({"bytes":0,"have":[false,false,false,false],"stored":true}),
        "still full: every source goes, and the write succeeds");
    check(&mut results, quota["always"]["name"] == "CacheError"
        && quota["always"]["kind"] == "quota"
        && quota["always"]["message"] == "bentoo/mail: this device is out of space for the mail cache",
        format!("still full with nothing left to evict: a typed error with a fixed sentence ({})", quota["always"]));
    check(&mut results, quota["after"]["stored"] == false && quota["after"]["still"] == true
        && quota["after"]["bytes"] == 0,
        "and the failed write stored nothing, while earlier messages are intact");
    drain(&mut p, &mut errors, &mut console, &mut strays, &base)?;

    // ═════════════════════════════════════════════════════ E. ten thousand
    h("E. 10,000 messages");
    let big = ev(&mut p, JS_BIG, Value::Null)?;
    let n = big["n"].as_f64().unwrap_or(f64::NAN);
    let put_ms = big["put"].as_f64().unwrap_or(f64::NAN);
    let reput_ms = big["reput"].as_f64().unwrap_or(f64::NAN);
    let list_ms = big["listMs"].as_f64().unwrap_or(f64::NAN);
    let all_ms = big["allMs"].as_f64().unwrap_or(f64::NAN);
    let page_ms = big["pageMs"].as_f64().unwrap_or(f64::NAN);
    let mem_put = big["memPut"].as_f64().unwrap_or(f64::NAN);
    let mem_list = big["memList"].as_f64().unwrap_or(f64::NAN);
    check(&mut results, big["counts"]["messages"] == 10000 && n == 5000.0
        && big["sorted"] == true && big["first"] == "M009999" && big["last"] == "M000001",
        "10,000 put; a mailbox of 5,000 lists all of them, newest first");
    check(&mut results, big["page"] == 50 && big["pageFirst"] == "M009999" && big["all"] == 10000,
        "its newest 50, and all 10,000 across mailboxes");
    check(&mut results, put_ms < PUT_BOUND_MS,
        format!("putMessages(10,000) in {put_ms:.0} ms (bound {PUT_BOUND_MS:.0} ms; putting the same 10,000 again {reput_ms:.0} ms)"));
    check(&mut results, list_ms < LIST_BOUND_MS,
        format!("a 5,000-message mailbox listed in {list_ms:.0} ms (bound {LIST_BOUND_MS:.0} ms; all 10,000 in {all_ms:.0} ms)"));
    check(&mut results, page_ms < PAGE_BOUND_MS,
        format!("its newest 50 in {page_ms:.1} ms (bound {PAGE_BOUND_MS:.0} ms)"));
    check(&mut results, big["memN"] == 5000 && big["memFirst"] == "M009999"
        && mem_put < PUT_BOUND_MS && mem_list < LIST_BOUND_MS,
        format!("in memory (a sealed document): put {mem_put:.0} ms, list {mem_list:.0} ms, within the same bounds"));
    drain(&mut p, &mut errors, &mut console, &mut strays, &base)?;

    // ═══════════════════════════════════════════════════════ F. closed and opened
    h("F. the browser is closed and opened again");
    ev(&mut p, JS_BEFORE_CLOSE, grant(TOKEN))?;
    drain(&mut p, &mut errors, &mut console, &mut strays, &base)?;
    p.command("Page.close", json!({}))?;
    drop(p);
    drop(browser);
    browser = Browser::launch_with_profile(&profile)?;
    p = launch_page(&browser, &base, &http_url, &device)?;
    let again = ev(&mut p, JS_AGAIN, Value::Null)?;
    check(&mut results, again["grant"] == grant(TOKEN),
        "the grant written before the browser closed decrypts in the new process");
    check(&mut results, again["extractable"] == false && again["exported"] != Value::Null,
        "the key read back from disk is still not extractable");
    check(&mut results, joins(&again["list"]) == "r3,r2,r1"
        && again["source"] == "Subject: kept\r\n\r\n",
        "the cached messages and a source are there");

    // ══════════════════════════════════════════════════════════ the whole run
    h("the whole run");
    leak_row(&mut results, &mut p, TOKEN, "http, at the end")?;
    let everywhere = ev(&mut p, JS_EVERYWHERE, json!(TOKEN))?;
    check(&mut results, everywhere == Value::Null,
        "no database of the origin holds the token in the clear");
    let logged = console.join("\n");
    check(&mut results, ![TOKEN, TOKEN2, "test-token-4"].iter().any(|t| logged.contains(t)),
        format!("the console never showed a token ({} lines logged)", console.len()));
    let joined_errors = errors.join("\n");
    check(&mut results, ![TOKEN, TOKEN2].iter().any(|t| joined_errors.contains(t)),
        format!("no page error, so none quoting a token ({}: {})", errors.len(), joined_errors));
    check(&mut results, errors.is_empty(), "no page error at all");
    let removed = ev(&mut p, JS_REMOVED, Value::Null)?;
    check(&mut results, removed["grants"] == 0 && removed["cache"] == 0,
        "removing the account (forget, then clear) leaves no grant record and no cache record");
    drain(&mut p, &mut errors, &mut console, &mut strays, &base)?;
    check(&mut results, strays.is_empty(),
        format!("no request to anywhere but the rig's own server ({})", strays.join(", ")));
    p.command("Page.close", json!({}))?;
    drop(p);
    drop(browser);
    drop(scratch);
    drop(lab);

    let failures = results.iter().filter(|(ok, _)| !*ok).count();
    if machine {
        println!(
            "{}",
            json!({"checks":results.len(),"failures":failures})
        );
    } else {
        println!("\n{}/{} checks passed", results.len() - failures, results.len());
    }
    if failures > 0 {
        return Err(invalid(format!("mail cache native rig: {failures} checks failed")));
    }
    Ok(())
}
