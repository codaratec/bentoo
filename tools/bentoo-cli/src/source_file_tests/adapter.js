// SPDX-License-Identifier: MIT
// Finite reviewed read-only capabilities; this is not a general Node filesystem.
const windows = __WINDOWS__;
const binaryFs = __BINARY_FS__;
const tempFs = __TEMP_FS__;
const pathResolve = __PATH_RESOLVE__;
let auditKey = JSON.parse(__KEY_JSON__);
let sourceCwd = __CWD__;
let table = new Map();
const auditSink = globalThis.__bentooSourceFileAudit;
if (typeof auditSink !== 'function') throw new Error('missing authenticated source-file audit sink');
const deny = () => {
  auditSink(auditKey, { op: 'denied' });
  throw new Error('unapproved read-only source-file capability');
};
const base64Alphabet='ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
function base64Bytes(text) {
  if(text.length%4!==0||!(/^[A-Za-z0-9+/]*={0,2}$/.test(text))) deny();
  const padding=text.endsWith('==')?2:text.endsWith('=')?1:0;
  const out=new Uint8Array(text.length/4*3-padding);
  let buffer=0,bits=0,at=0;
  for(let i=0;i<text.length-padding;i++){
    const value=base64Alphabet.indexOf(text[i]);
    if(value<0) deny();
    buffer=(buffer<<6)|value;bits+=6;
    if(bits>=8){bits-=8;out[at++]=(buffer>>>bits)&0xff;}
  }
  if(bits>0&&(buffer&((1<<bits)-1))!==0) deny();
  return out;
}
for(const [path,value] of Object.entries(__TABLE__)) {
  const normalizedKey=key(path);
  if(table.has(normalizedKey)) deny();
  if(value.binary) {
    if(!binaryFs || typeof value.base64 !== 'string') deny();
    value.bytes_value = base64Bytes(value.base64);
  }
  table.set(normalizedKey,Object.freeze(value));
}
function string(value) { if (typeof value !== 'string' || value.includes('\0')) return deny(); return value; }
function key(path) { path = string(path); return windows ? path.replaceAll('/', '\\').toLowerCase() : path; }
function normalized(path) {
  path = string(path);
  const sep = windows ? '\\' : '/';
  if (windows) path = path.replaceAll('/', '\\');
  let prefix = '', rest = path;
  if (windows && /^[A-Za-z]:\\/.test(rest)) { prefix = rest.slice(0, 3); rest = rest.slice(3); }
  else if (windows && rest.startsWith('\\\\')) {
    const match = /^\\\\([^\\]+)\\([^\\]+)(?:\\|$)/.exec(rest);
    if (!match) return deny();
    prefix = '\\\\' + match[1] + '\\' + match[2] + '\\'; rest = rest.slice(match[0].length);
  } else if (rest.startsWith(sep)) { prefix = sep; rest = rest.slice(1); }
  else if (windows && /^[A-Za-z]:/.test(rest)) return deny(); // drive-relative C:foo is not admitted.
  const parts = [];
  for (const part of rest.split(sep)) {
    if (!part || part === '.') continue;
    if (part === '..') {
      if (parts.length && parts.at(-1) !== '..') parts.pop();
      else if (!prefix) parts.push('..');
    } else parts.push(part);
  }
  let result = prefix + parts.join(sep);
  result ||= '.';
  if (path.endsWith(sep) && !result.endsWith(sep)) result += sep;
  return result;
}
export function join(...parts) {
  if (!parts.length) return '.';
  for (const part of parts) string(part);
  return normalized(parts.filter(Boolean).join(windows ? '\\' : '/'));
}
export function resolve(...parts) {
  if (!pathResolve || !parts.length) return deny();
  const first = string(parts[0]);
  const absolute = windows
    ? /^[A-Za-z]:[\\/]/.test(first) || first.startsWith('\\\\')
    : first.startsWith('/');
  if (!absolute) return deny();
  return normalized(parts.join(windows ? '\\' : '/'));
}
// Bounded Node-compatible `path.relative` for the offline policy rig, whose
// discovered source paths are all normalized children of its canonical root.
export function relative(from, to) {
  if (arguments.length !== 2) return deny();
  const sep = windows ? '\\' : '/';
  const a = normalized(string(from)), b = normalized(string(to));
  const strip = (p) => (p.length > 1 && p.endsWith(sep) ? p.slice(0, -1) : p);
  const pa = strip(a).split(sep), pb = strip(b).split(sep);
  let shared = 0;
  while (shared < pa.length && shared < pb.length && pa[shared] === pb[shared]) shared++;
  const up = pa.length - shared;
  return up === 0 && pb.length === shared ? '.' : [...Array(up).fill('..'), ...pb.slice(shared)].join('/');
}
export function dirname(path) {
  path = string(path);
  const separator = windows ? /[\\/]/ : /\//;
  const unc = windows ? /^[\\/]{2}[^\\/]+[\\/][^\\/]+/.exec(path) : null;
  const root = windows && /^[A-Za-z]:/.test(path) ? (/^[A-Za-z]:[\\/]/.test(path) ? 3 : 2)
    : unc ? unc[0].length + (path.length > unc[0].length ? 1 : 0)
      : separator.test(path[0] || '') ? 1 : 0;
  let end = path.length;
  while (end > root && separator.test(path[end - 1])) end--;
  for (let at = end - 1; at >= root; at--) {
    if (separator.test(path[at])) return !windows && root === 1 && at === 1 ? '//' : path.slice(0, at);
  }
  return root ? path.slice(0, root) : '.';
}
export function fileURLToPath(value) {
  if (arguments.length !== 1) return deny();
  let url;
  try { url = value instanceof URL ? value : new URL(string(value)); } catch { return deny(); }
  if (url.protocol !== 'file:' || /%2f/i.test(url.pathname) || (windows && /%5c/i.test(url.pathname))) return deny();
  let path;
  try { path = decodeURIComponent(url.pathname); } catch { return deny(); }
  if (windows) {
    path = path.replaceAll('/', '\\');
    if (url.hostname) return '\\\\' + url.hostname + path;
    if (!/^\\[A-Za-z]:\\/.test(path)) return deny();
    return path.slice(1);
  }
  if (url.hostname) return deny();
  return path;
}
function entry(path) {
  try { if (path instanceof URL) path = fileURLToPath(path); } catch { return deny(); }
  path = string(path);
  // A reviewed rig with an authenticated canonical CWD context may use
  // repo-relative paths exactly as Node does with the repo as cwd. The
  // resulting absolute path is still audited on every read.
  if (sourceCwd && !path.startsWith('/') && !(windows && /^[A-Za-z]:/.test(path)) && !path.startsWith('\\'))
    path = join(sourceCwd.root, path);
  // Directories have a canonical key without a trailing separator; Node's
  // readdirSync treats "dir/" and "dir" as the same directory.
  const value = table.get(key(path)) ?? (path.endsWith('/') || path.endsWith('\\')
    ? table.get(key(path.slice(0, -1))) : undefined);
  if (!value) return deny();
  return value;
}
// A bounded virtual temp filesystem. When the reviewed rig's registry gate
// admits it, tmpdir/mkdirSync/writeFileSync/rmSync operate on an in-memory
// tree rooted at one fixed marker directory, every operation is audited with
// its exact content, and readdirSync lists the virtual tree directly (Rust
// replays the audited operations and re-derives the same listing). Nothing
// outside the marker directory, and no other operation, is admitted.
const TEMP_ROOT = '/bentoo-temp';
const IDENTITY_PLACEHOLDER = '__bentooPeopleIdentityModule';
const KERNEL_PREFIX = '__bentooKernelModule__';
const tempRootPath = () => normalized(TEMP_ROOT);
const tempModules = new Map(Object.entries(__TEMP_MODULES__));
const tempBlobUrls = new Map();
const kernelBlobUrls = new Map();
let tempBlobCounter = 0;
let identityBlobUrl = null;
const tempBlobUrl = (js) => URL.createObjectURL(new Blob([js], { type: 'text/javascript' }));
const kernelBlob = (name) => {
  let url = kernelBlobUrls.get(name);
  if (url === undefined) {
    const js = tempModules.get(name);
    if (js === undefined) return deny();
    url = tempBlobUrl(js.replace(new RegExp('"' + KERNEL_PREFIX + '([^"]+)"', 'g'), (_, nested) => '"' + kernelBlob(nested) + '"'));
    kernelBlobUrls.set(name, url);
  }
  return url;
};
const kernelIdentityBlob = () => {
  if (identityBlobUrl === null) {
    const js = tempModules.get('@bentoo/kernel-identity');
    if (js === undefined) return deny();
    identityBlobUrl = tempBlobUrl(js);
  }
  return identityBlobUrl;
};
const tempRel = (path) => {
  if (!tempFs) return deny();
  path = string(path);
  if (path.endsWith('/') || path.endsWith('\\')) return deny();
  const normalizedPath = normalized(path);
  const root = tempRootPath();
  if (normalizedPath !== root && !normalizedPath.startsWith(root + (windows ? '\\' : '/'))) return deny();
  const rel = normalizedPath.slice(root.length + 1);
  if (!rel || rel.split(windows ? '\\' : '/').some((part) => !part || part === '.' || part === '..')) return deny();
  return rel.replaceAll('\\', '/');
};
const tempDirs = new Map();
const tempChildren = (rel) => {
  let kids = tempDirs.get(rel);
  if (!kids) { kids = []; tempDirs.set(rel, kids); }
  return kids;
};
const tempHex = (text) => {
  const bytes = new TextEncoder('utf-8').encode(text);
  let out = '';
  for (const byte of bytes) out += (byte >>> 4).toString(16) + (byte & 15).toString(16);
  return out;
};
export function tmpdir() {
  if (arguments.length !== 0 || !tempFs) return deny();
  return TEMP_ROOT;
}
export function mkdirSync(path, options) {
  if (arguments.length !== 2 || !tempFs) return deny();
  const descriptors = Object.getOwnPropertyDescriptors(options);
  if (!options || typeof options !== 'object' || ![Object.prototype, null].includes(Object.getPrototypeOf(options))
    || Reflect.ownKeys(descriptors).length !== 1 || !Object.hasOwn(descriptors, 'recursive')
    || !Object.hasOwn(descriptors.recursive, 'value') || descriptors.recursive.value !== true) return deny();
  const rel = tempRel(path);
  let walked = '';
  for (const part of rel.split('/')) {
    walked = walked ? walked + '/' + part : part;
    if (tempDirs.get(walked) === undefined) tempDirs.set(walked, []);
  }
  const parentRel = rel.includes('/') ? rel.slice(0, rel.lastIndexOf('/')) : '';
  if (!tempChildren(parentRel).some(([name]) => name === rel.slice(rel.lastIndexOf('/') + 1)))
    tempChildren(parentRel).push([rel.slice(rel.lastIndexOf('/') + 1), true]);
  auditSink(auditKey, { op: 'temp-mkdir', path: rel });
  return undefined;
}
export function writeFileSync(path, data) {
  if (arguments.length !== 2 || !tempFs || typeof data !== 'string' || data.includes('\0') || data.length > 98304) return deny();
  const rel = tempRel(path);
  const parentRel = rel.includes('/') ? rel.slice(0, rel.lastIndexOf('/')) : '';
  if (parentRel && tempDirs.get(parentRel) === undefined) return deny();
  const name = rel.slice(rel.lastIndexOf('/') + 1);
  const kids = tempChildren(parentRel);
  const existing = kids.find(([kid]) => kid === name);
  if (existing && existing[1]) return deny();
  if (!existing) kids.push([name, false]);
  const hex = tempHex(data);
  auditSink(auditKey, { op: 'temp-write', path: rel, bytes: hex.length / 2, hex });
  return undefined;
}
export function rmSync(path, options) {
  if (arguments.length !== 2 || !tempFs) return deny();
  const descriptors = Object.getOwnPropertyDescriptors(options);
  if (!options || typeof options !== 'object' || ![Object.prototype, null].includes(Object.getPrototypeOf(options))
    || Reflect.ownKeys(descriptors).length !== 2 || !Object.hasOwn(descriptors, 'recursive')
    || !Object.hasOwn(descriptors, 'force') || !Object.hasOwn(descriptors.recursive, 'value')
    || !Object.hasOwn(descriptors.force, 'value') || descriptors.recursive.value !== true
    || descriptors.force.value !== true) return deny();
  const rel = tempRel(path);
  const prefix = rel + '/';
  for (const key of [...tempDirs.keys()]) {
    if (key === rel || key.startsWith(prefix)) tempDirs.delete(key);
  }
  const parentRel = rel.includes('/') ? rel.slice(0, rel.lastIndexOf('/')) : '';
  const name = rel.slice(rel.lastIndexOf('/') + 1);
  const kids = tempChildren(parentRel);
  const at = kids.findIndex(([kid]) => kid === name);
  if (at >= 0) kids.splice(at, 1);
  auditSink(auditKey, { op: 'temp-rm', path: rel });
  return undefined;
}
// A temp copy becomes a module: the capability serves the reviewed
// pre-transformed JavaScript for exactly the paths the pinned rig writes, and
// the copy's kernel-identity import is pointed at the transformed pinned
// identity module instead of an unimportable file URL.
export function pathToFileURL(path) {
  if (arguments.length !== 1 || !tempFs) return deny();
  path = string(path);
  const slashed = path.replaceAll('\\', '/');
  const markerAt = slashed.indexOf('/kernel/src/');
  if (markerAt >= 0) {
    const name = slashed.slice(markerAt + '/kernel/src/'.length);
    if (!tempModules.has(name)) return deny();
    const href = 'file:///' + slashed;
    auditSink(auditKey, { op: 'temp-kernel-href', path: href });
    return new URL(href);
  }
  const rel = tempRel(path);
  let url = tempBlobUrls.get(rel);
  if (url === undefined) {
    const js = tempModules.get(rel);
    if (js === undefined)  return deny();
    let resolved = js.replace(new RegExp('"' + KERNEL_PREFIX + '([^"]+)"', 'g'), (_, name) => '"' + kernelBlob(name) + '"');
    if (resolved.includes(IDENTITY_PLACEHOLDER)) {
      resolved = resolved.split(IDENTITY_PLACEHOLDER).join(kernelIdentityBlob());
    }
    url = tempBlobUrl(resolved);
    tempBlobUrls.set(rel, url);
  }
  auditSink(auditKey, { op: 'temp-module', path: rel });
  return new URL(url);
}
export function mkdtempSync(pattern) {
  if (arguments.length !== 1 || !tempFs || typeof pattern !== 'string') return deny();
  const rel = tempRel(pattern);
  tempBlobCounter += 1;
  const suffix = 'bt' + String(tempBlobCounter).padStart(4, '0');
  const name = rel + suffix;
  tempDirs.set(name, []);
  tempChildren('').push([name, true]);
  auditSink(auditKey, { op: 'temp-mkdt', path: name });
  return pattern + suffix;
}
export function realpathSync(path) {
  if (arguments.length !== 1 || !tempFs) return deny();
  const rel = tempRel(path);
  if (tempDirs.get(rel) === undefined) return deny();
  auditSink(auditKey, { op: 'temp-realpath', path: rel });
  return string(path);
}
export function readFileSync(path, encoding) {
  if (arguments.length === 2 && encoding === 'utf8') {
    const value = entry(path);
    if (value.directory) return deny();
    if (value.missing) {
      auditSink(auditKey, {op:'read-missing', path:value.path, missing:true, sha256:null, bytes:0});
      throw Object.assign(new Error('ENOENT: reviewed missing source-file'), {code:'ENOENT'});
    }
    auditSink(auditKey, {op:'read', path:value.path, sha256:value.sha256, bytes:value.bytes});
    return value.text;
  }
  if (binaryFs && arguments.length === 1) {
    const value = entry(path);
    if (value.directory || !value.bytes_value) return deny();
    auditSink(auditKey, {op:'read', path:value.path, binary:true, sha256:value.sha256, bytes:value.bytes});
    return value.bytes_value;
  }
  return deny();
}
export function existsSync(path) {
  if (arguments.length !== 1) return deny();
  const value = entry(path);
  if (value.directory) {
    auditSink(auditKey, {op:'exists-directory', path:value.path, sha256:value.sha256, count:value.entries.length, order_mode:value.order_mode});
    return true;
  }
  auditSink(auditKey, {op:'exists', path:value.path, missing:!!value.missing, sha256:value.sha256 ?? null, bytes:value.bytes ?? 0});
  return !value.missing;
}
function dirent(item) {
  const target = Object.freeze({name:item.name,
    isFile(...args) {if(args.length) return deny();return item.kind==='file'},
    isDirectory(...args) {if(args.length) return deny();return item.kind==='directory'},
    isSymbolicLink(...args) {if(args.length) return deny();return false},
  });
  return new Proxy(target, {
    get(object,property) {if(!Object.hasOwn(object,property)) return deny();return object[property]},
    set:deny, defineProperty:deny, deleteProperty:deny, setPrototypeOf:deny,
  });
}
export function readdirSync(path, options) {
  if(arguments.length<1 || arguments.length>2) return deny();
  let withTypes=false;
  if(arguments.length===2) {
    try {
    if(!options || typeof options!=='object' || ![Object.prototype,null].includes(Object.getPrototypeOf(options))) return deny();
    const descriptors=Object.getOwnPropertyDescriptors(options);
    if(Reflect.ownKeys(descriptors).length!==1 || !Object.hasOwn(descriptors,'withFileTypes') || !Object.hasOwn(descriptors.withFileTypes,'value') || descriptors.withFileTypes.value!==true) return deny();
    withTypes=true;
    } catch {return deny()}
  }
  if (tempFs) {
    const rel = tempRel(path);
    const kids = tempDirs.get(rel);
    if (kids !== undefined) {
      const kindOf = ([, isDir]) => (isDir ? 'directory' : 'file');
      auditSink(auditKey, { op: 'temp-readdir', path: rel, count: kids.length, names: kids.map(([name]) => name), kinds: kids.map(kindOf), with_file_types: withTypes });
      return withTypes ? kids.map(([name, isDir]) => dirent({ name, kind: isDir ? 'directory' : 'file' })) : kids.map(([name]) => name);
    }
    if (normalized(string(path instanceof URL ? fileURLToPath(path) : path)) === tempRootPath()) return deny();
  }
  const value=entry(path);
  if(value.missing_directory) {
    auditSink(auditKey, {op:'readdir-missing', path:value.path, missing:true, sha256:null, bytes:0});
    throw Object.assign(new Error('ENOENT: reviewed missing source-file directory'), {code:'ENOENT'});
  }
  if(!value.directory) return deny();
  auditSink(auditKey, {op:'readdir', path:value.path, sha256:value.sha256, count:value.entries.length, order_mode:value.order_mode, with_file_types:withTypes});
  return withTypes ? value.entries.map(dirent) : value.entries.map(item=>item.name);
}
// A bounded statSync: the reviewed sweeping rig classifies each captured
// entry before reading it. Only `isDirectory`/`isFile`/`isSymbolicLink` over a
// snapshot record are admitted; every other member, argument or encoding is
// refused, and the audit names the record like every other read.
export function statSync(path) {
  if (arguments.length !== 1) return deny();
  const value = entry(path);
  if (value.missing || value.missing_directory) {
    auditSink(auditKey, {op:'stat-missing', path:value.path, missing:true, sha256:null, bytes:0});
    throw Object.assign(new Error('ENOENT: reviewed missing source-file stat'), {code:'ENOENT'});
  }
  const directory = !!value.directory;
  auditSink(auditKey, directory
    ? {op:'stat-directory', path:value.path, sha256:value.sha256, bytes:0, count:value.entries.length, order_mode:value.order_mode}
    : {op:'stat', path:value.path, sha256:value.sha256, bytes:value.bytes});
  return Object.freeze({
    isDirectory(...args) { if (args.length) return deny(); return directory; },
    isFile(...args) { if (args.length) return deny(); return !directory; },
    isSymbolicLink(...args) { if (args.length) return deny(); return false; },
  });
}
export function writeFileSyncDenied() {
  return deny();
}
export function originalCwd() {
  if(arguments.length!==0 || !sourceCwd) return deny();
  auditSink(auditKey,{op:'cwd',path:'.',sha256:sourceCwd.sha256,bytes:sourceCwd.bytes});
  return sourceCwd.root;
}
