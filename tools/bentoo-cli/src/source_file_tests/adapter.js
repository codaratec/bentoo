// SPDX-License-Identifier: MIT
// Finite reviewed read-only capabilities; this is not a general Node filesystem.
const windows = __WINDOWS__;
const binaryFs = __BINARY_FS__;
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
  if (value.missing || value.missing_directory) return deny();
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
