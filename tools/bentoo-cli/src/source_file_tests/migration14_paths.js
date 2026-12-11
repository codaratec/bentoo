// SPDX-License-Identifier: MIT
// Opt-in protocol paths for two whole pinned original browser-executed rigs.
// This is NOT a general Node ABI: type-micro alone uses three explicit URL
// pathname aliases (its original pathname + ../ is not a Windows fs path).
// Alias values are references to exact captured entries, never decoded string
// paths or a wildcard. All read audits still name the same captured input.
const directories=new Set();
for(const path of approvedDirectories) directories.add(key(path));
const aliases=new Map();
for(const [alias,target] of approvedAliases) {
  const k=key(alias),value=table.get(key(target));
  if(!value||value.directory||value.missing||aliases.has(k)) deny();
  const actual=table.get(k);
  if(actual&&actual!==value) deny();
  aliases.set(k,value);
}
entry=function(path) {
  try {if(path instanceof URL)path=fileURLToPath(path)}catch{return deny()}
  path=string(path);
  const sep=windows?'\\':'/';
  const raw=windows?path.replaceAll('/','\\'):path;
  let prefix,rest;
  if(windows&&/^[A-Za-z]:\\/.test(raw)){prefix=raw.slice(0,3);rest=raw.slice(3)}
  else if(windows&&raw.startsWith('\\\\')){
    const unc=/^\\\\([^\\]+)\\([^\\]+)(?:\\|$)/.exec(raw);
    if(!unc)return deny();prefix='\\\\'+unc[1]+'\\'+unc[2]+'\\';rest=raw.slice(unc[0].length);
  }else if(raw.startsWith(sep)){prefix=sep;rest=raw.slice(1)}
  else{
    // A bare relative path is admitted only when the gated rig's own pinned
    // spelling aliases it to a captured entry (the original Node cwd read).
    const alias=aliases.get(key(raw));
    if(alias)return alias;
    return deny()
  }
  const parts=rest.split(sep),walk=[];
  // Every directory actually traversed must exist in the native verified
  // snapshot. An unknown/nonexistent/file/../ path cannot be lexically hidden.
  for(let i=0;i<parts.length;i++){
    const part=parts[i];
    if(!part)continue;
    if(part==='.'||part==='..'){
      if(!directories.has(key(prefix+walk.join(sep))))return deny();
      if(part==='..'){if(!walk.length)return deny();walk.pop()}
    }else{
      walk.push(part);
      if(i<parts.length-1&&!directories.has(key(prefix+walk.join(sep))))return deny();
    }
  }
  const resolved=prefix+walk.join(sep);
  const value=table.get(key(resolved))||aliases.get(key(resolved));
  if(!value)return deny();
  const last=parts.at(-1);
  if((!last||last==='.'||last==='..')&&!value.directory)return deny();
  return value;
};
