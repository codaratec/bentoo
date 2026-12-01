// SPDX-License-Identifier: MIT
// Copyright (c) 2026 The bentoo authors
// Native-packer copy of the shipped synchronous cascade loader. Keep the
// mounted/locked/refused contract and lazy Trusted Types fallback intact.
(async () => {
  var violations = 0
  document.addEventListener('securitypolicyviolation', function () { violations++ })
  var card = function () {
    var d = document.createElement('div')
    d.style.cssText = 'position:fixed;inset:0;display:flex;align-items:center;justify-content:center;background:#0D1B2E;color:#F2F0EA;font:16px/1.6 sans-serif;text-align:center;padding:40px;z-index:99999'
    document.body.appendChild(d)
    var s = document.getElementById('bento-splash'); if (s) s.remove()
    return d
  }
  var failText = function (text) { card().textContent = text }
  if (typeof Uint8Array === 'undefined' || typeof TextDecoder === 'undefined') {
    failText('This is a ' + __BENTOO_KIND__ + '. Opening it needs a current browser. Nothing is lost: your data is plain readable JSON inside this same file, in the block marked "bento-doc".')
    return
  }
  __BENTOO_INFLATER__
  var B86 = __BENTOO_ALPHABET__
  var b86v = new Int16Array(128); for (var q = 0; q < 128; q++) b86v[q] = -1
  for (var q = 0; q < 86; q++) b86v[B86.charCodeAt(q)] = q
  var b86decode = function (t) {
    var n = t.length, full = (n / 5) | 0, rest = n - full * 5
    if (rest === 1) throw new Error('base86: invalid trailing character')
    var out = new Uint8Array(full * 4 + (rest ? rest - 1 : 0)), o = 0, i = 0, v
    var c = function (j) { var x = t.charCodeAt(j), y = x < 128 ? b86v[x] : -1; if (y < 0) throw new Error('base86: bad character'); return y }
    for (; i + 5 <= n; i += 5) {
      v = (((c(i) * 86 + c(i + 1)) * 86 + c(i + 2)) * 86 + c(i + 3)) * 86 + c(i + 4)
      out[o++] = (v / 16777216) & 255; out[o++] = (v >>> 16) & 255; out[o++] = (v >>> 8) & 255; out[o++] = v & 255
    }
    if (rest) {
      v = 0
      for (var k = 0; k < 5; k++) v = v * 86 + (k < rest ? c(i + k) : 85)
      var tail = [(v / 16777216) & 255, (v >>> 16) & 255, (v >>> 8) & 255, v & 255]
      for (var k2 = 0; k2 < rest - 1; k2++) out[o++] = tail[k2]
    }
    return out
  }
  var inflate = function (id) {
    var el = document.getElementById(id)
    if (!el) throw new Error('Missing runtime payload: ' + id)
    return new TextDecoder().decode(inflateRaw(b86decode(el.textContent.trim())))
  }
  try {
    var css = inflate('bento-rt-css')
    var old = document.querySelectorAll('style')
    for (var i = 0; i < old.length; i++) {
      if (old[i].hasAttribute('data-bento-transient') || old[i].textContent === css) old[i].remove()
    }
    var st = document.createElement('style')
    st.id = 'bento-rt-style'
    st.setAttribute('data-bento-transient', '')
    st.textContent = css
    document.head.appendChild(st)
    var js = inflate('bento-rt')
    var tried = [], path = null, tt = 'none'
    var installTT = function () {
      if (tt !== 'none' || !(window.trustedTypes && window.trustedTypes.createPolicy)) return
      tt = 'installed'
      try { window.trustedTypes.createPolicy('bento', { createScript: function (s) { return s } }) } catch (e) { tried.push('tt bento: ' + (e && e.message)) }
      if (!window.trustedTypes.defaultPolicy) {
        try { window.trustedTypes.createPolicy('default', { createHTML: function (s) { return s }, createScript: function (s) { return s }, createScriptURL: function (s) { return s } }) } catch (e) { tried.push('tt default: ' + (e && e.message)) }
      }
    }
    var needsTT = function (e) { return !!(e && /Trusted(Script|HTML)/.test(String(e.message))) && tt === 'none' }
    var mounted = function () { return !!(window.bento && (window.bento.doc || window.bento.locked || window.bento.refused)) }
    var runNow = function (name, fn) {
      if (mounted()) return true
      var threw = false
      try { fn() } catch (e) { threw = true; tried.push(name + ': ' + (e && e.name) + ': ' + (e && e.message)) }
      var okp = mounted()
      if (threw && !okp) return false
      tried.push(name + (okp ? ': ok' : ': ran, no app (refused, or the app did not mount)'))
      if (okp) path = name
      return okp
    }
    var viaInline = function () {
      var sc = document.createElement('script')
      sc.id = 'bento-rt-script'
      sc.setAttribute('data-bento-transient', '')
      var src = "'use strict';" + js + '\n//# sourceURL=__BENTOO_SOURCE_URL__'
      try { sc.textContent = src } catch (e) {
        if (!needsTT(e)) throw e
        tried.push('inline sink: ' + (e && e.message)); installTT(); sc.textContent = src
      }
      document.body.appendChild(sc)
      if (!mounted()) sc.remove()
    }
    var viaFunction = function () {
      var run = function () { new Function("'use strict';" + js + '\n//# sourceURL=__BENTOO_SOURCE_URL__')() }
      try { run() } catch (e) { if (!needsTT(e)) throw e; tried.push('function sink: ' + (e && e.message)); installTT(); run() }
    }
    runNow('inline', viaInline)
    if (!path) runNow('function', viaFunction)
    if (!path) {
      var why = null, url = null
      var onv = function (e) { if (e.blockedURI === 'blob') why = e.violatedDirective + ' blocked blob' }
      document.addEventListener('securitypolicyviolation', onv)
      try { url = URL.createObjectURL(new Blob([js], { type: 'text/javascript' })); await import(url) }
      catch (e) { why = why || ((e && e.name) + ': ' + (e && e.message)) }
      finally { if (url) URL.revokeObjectURL(url) }
      document.removeEventListener('securitypolicyviolation', onv)
      var okb = mounted()
      tried.push('blob' + (okb ? ': ok' : why ? ': ' + why : ': imported, no app'))
      if (okb) path = 'blob'
    }
    if (!path) throw new Error('every loader path was refused: ' + tried.join('; '))
    if (window.bento) window.bento.loader = { path: path, tried: tried, tt: tt, violations: violations }
  } catch (e) { failText('This file could not start: ' + (e && e.message ? e.message : e)) }
})()
