import { readFile, readdir, lstat, realpath, mkdir, writeFile, link, unlink, rmdir, rm, open, rename } from 'node:fs/promises';
import { constants } from 'node:fs';
import { dirname, basename, resolve, relative, join, sep, isAbsolute } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createHash, randomUUID } from 'node:crypto';

const root = dirname(dirname(fileURLToPath(import.meta.url)));
const safePath = (path) => typeof path === 'string' && !path.includes('\\') && !path.includes(':')
  && !/[\u0000-\u001f\u007f]/u.test(path) && path.split('/').every((part) => part && !part.startsWith('.'));
const b64 = (bytes) => Buffer.from(bytes).toString('base64');
const responseLimit = 256 * 1024 * 1024;

export async function rust(input, wasm = process.env.DESEN_CLI_WASM ?? join(root, 'dist/desen_cli.wasm')) {
  const { instance } = await WebAssembly.instantiate(await readFile(wasm));
  const api = instance.exports;
  const bytes = Buffer.from(JSON.stringify(input));
  const pointer = api.desen_cli_alloc(bytes.length);
  new Uint8Array(api.memory.buffer, pointer, bytes.length).set(bytes);
  const length = api.desen_cli_execute(pointer, bytes.length);
  return JSON.parse(Buffer.from(api.memory.buffer, api.desen_cli_output_ptr(), length).toString('utf8'));
}

export async function folder(given, cwd) {
  if (given) return resolve(cwd, given);
  if (await exists(join(cwd, 'package.dsn'))) return cwd;
  if (await exists(join(cwd, 'desen.package'))) return join(cwd, 'desen.package');
  const candidates = [];
  const entries = await readdir(join(cwd, 'desen'), { withFileTypes: true }).catch((error) => {
    if (error.code === 'ENOENT') return [];
    throw error;
  });
  for (const entry of entries) {
    if (!entry.isDirectory()) continue;
    if (entry.name.endsWith('.desen')) candidates.push(join(cwd, 'desen', entry.name));
    else for (const project of await readdir(join(cwd, 'desen', entry.name), { withFileTypes: true })) {
      if (project.isDirectory() && await exists(join(cwd, 'desen', entry.name, project.name, 'desen.package')))
        candidates.push(join(cwd, 'desen', entry.name, project.name, 'desen.package'));
    }
  }
  if (candidates.length !== 1) {
    const error = new Error('give one package folder with --package');
    error.code = candidates.length ? 'DESEN_AMBIGUOUS_PACKAGE' : 'DESEN_NO_PACKAGE';
    throw error;
  }
  return candidates[0];
}
export function bindingFolder(directory) { return join(dirname(directory), 'bindings.json'); }
async function exists(path) { return lstat(path).then(() => true, (error) => { if (error.code === 'ENOENT') return false; throw error; }); }

export async function filesOf(dir) {
  const base = await realpath(dir);
  const files = Object.create(null), notRegular = [];
  let size = 0;
  async function walk(parts) {
    const directory = join(base, ...parts);
    if (await realpath(directory) !== directory) throw new Error('package directory changed or contains a symbolic link');
    const entries = await readdir(directory, { withFileTypes: true });
    for (const entry of entries) {
      if (entry.name.startsWith('.')) continue;
      const path = [...parts, entry.name].join('/');
      if (!safePath(path)) throw new Error('invalid package path');
      if (entry.isDirectory()) await walk([...parts, entry.name]);
      else if (entry.isFile()) {
        const target = join(base, path);
        if (await realpath(target) !== target) throw new Error('package file changed or contains a symbolic link');
        const handle = await open(target, constants.O_RDONLY | constants.O_NOFOLLOW);
        let bytes;
        try {
          const stat = await handle.stat();
          if (!stat.isFile()) throw new Error('package path is no longer a regular file');
          if (stat.size > 64 * 1024 * 1024) throw new Error('package size limit exceeded');
          bytes = await handle.readFile();
        }
        finally { await handle.close(); }
        size += bytes.length;
        if (bytes.length > 64 * 1024 * 1024 || size > 256 * 1024 * 1024) throw new Error('package size limit exceeded');
        files[path] = b64(bytes);
      } else notRegular.push(path);
    }
  }
  await walk([]); return { files, notRegular };
}

function diagnosticLine(d, prefix) {
  const location = d.line === undefined ? '' : `:${d.line}:${d.column}`;
  return `${prefix}${d.file ?? ''}${location}: ${d.severity === 'error' ? 'E' : 'W'} ${d.code} ${d.message}`;
}

export function archiveFiles(bytes) {
  bytes = Buffer.from(bytes);
  if (!bytes.subarray(0, 8).equals(Buffer.from('DSNPKG1\n'))) throw new Error('invalid package archive');
  const files = Object.create(null); let offset = 8, previous = null;
  while (offset < bytes.length) {
    const end = bytes.indexOf(0, offset);
    if (end < offset || end + 9 > bytes.length) throw new Error('truncated package archive');
    const pathBytes = bytes.subarray(offset, end);
    const path = new TextDecoder('utf-8', { fatal: true }).decode(pathBytes);
    if (!safePath(path) || (previous && Buffer.compare(previous, pathBytes) >= 0)) throw new Error('unsafe or unordered package archive');
    const size = bytes.readBigUInt64BE(end + 1);
    if (size > 64n * 1024n * 1024n || size > BigInt(bytes.length - end - 9)) throw new Error('invalid archive length');
    offset = end + 9; files[path] = b64(bytes.subarray(offset, offset + Number(size))); offset += Number(size); previous = pathBytes;
  }
  for (const path of Object.keys(files)) {
    const parts = path.split('/'); for (let i = 1; i < parts.length; i++) if (Object.hasOwn(files, parts.slice(0, i).join('/'))) throw new Error('archive file/directory collision');
  }
  return files;
}

async function responseBytes(response) {
  const reader = response.body?.getReader();
  if (!reader) return Buffer.alloc(0);
  const chunks = []; let size = 0;
  try {
    for (;;) {
      const { done, value } = await reader.read();
      if (done) return Buffer.concat(chunks, size);
      if (value.byteLength > responseLimit - size) {
        await reader.cancel('registry response too large').catch(() => {});
        throw new Error('registry response too large');
      }
      size += value.byteLength; chunks.push(Buffer.from(value));
    }
  } finally { reader.releaseLock(); }
}

// Both names are claimed exclusively. A concurrent operation can never be
// overwritten by a directory rename or a bindings-file rename.
export async function installPull(staging, bindingTemp, destination, bindingPath, paths) {
  const directories = [], installed = [];
  try {
    await mkdir(destination); directories.push(destination);
    const made = new Set([destination]);
    for (const path of paths) {
      const parts = path.split('/');
      for (let i = 1; i < parts.length; i++) {
        const directory = join(destination, ...parts.slice(0, i));
        if (!made.has(directory)) {
          await mkdir(directory); directories.push(directory); made.add(directory);
        }
      }
      const source = join(staging, path), target = join(destination, path);
      const stat = await lstat(source);
      await link(source, target); installed.push({ path: target, stat });
    }
    const stat = await lstat(bindingTemp);
    await link(bindingTemp, bindingPath); installed.push({ path: bindingPath, stat });
  } catch (error) {
    for (const file of installed.reverse()) {
      const stat = await lstat(file.path).catch(() => null);
      if (stat?.dev === file.stat.dev && stat?.ino === file.stat.ino) await unlink(file.path).catch(() => {});
    }
    // Remove only empty directories created here; concurrent user files stay.
    for (const directory of directories.reverse()) await rmdir(directory).catch(() => {});
    throw error;
  }
}

function registryUrl(registry) {
  const url = new URL(registry ?? 'https://desen.run/');
  if (url.protocol !== 'https:' && !(url.protocol === 'http:' && ['127.0.0.1', 'localhost', '[::1]'].includes(url.hostname))) throw new Error('registry must use HTTPS or loopback HTTP');
  if (url.username || url.password || url.hash || url.search) throw new Error('invalid registry URL');
  if (!url.href.endsWith('/')) url.pathname += '/';
  return url;
}

async function request(url, fetcher, options = {}) {
  const response = await fetcher(url, { signal: AbortSignal.timeout(30000), redirect: 'error', ...options });
  const wire = await responseBytes(response);
  const value = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(wire));
  if (!response.ok) throw new Error(value.error ?? `registry returned ${response.status}`);
  return value;
}

async function verify(publication, identity, runner) {
  if (publication.identity !== identity || !/^[0-9a-f]{64}$/u.test(publication.hash) || typeof publication.archive?.data !== 'string') throw new Error('invalid publication metadata');
  const archive = Buffer.from(publication.archive.data, 'base64');
  if (b64(archive) !== publication.archive.data || createHash('sha256').update(archive).digest('hex') !== publication.hash) throw new Error('published archive hash mismatch');
  const files = archiveFiles(archive);
  const prepared = await runner({ operation: 'bindings', files });
  if (prepared.exit !== 0 || prepared.identity !== identity) throw new Error(prepared.error ?? 'published package failed verification');
  if (prepared.version !== publication.version || prepared.engine !== publication.engine) throw new Error('publication metadata does not match its package');
  return { files, prepared };
}

function bindingIdentity(text) {
  const value = JSON.parse(text);
  if (value.desen !== 1 || !/^[a-z0-9]+(?:-[a-z0-9]+)*\/[a-z0-9]+(?:-[a-z0-9]+)*$/u.test(value.package ?? '')) throw new Error('invalid bindings package identity');
  return value.package;
}

async function regularText(path) {
  const handle = await open(path, constants.O_RDONLY | constants.O_NOFOLLOW);
  try {
    const stat = await handle.stat();
    if (!stat.isFile()) throw new Error('bindings must be an ordinary file');
    if (stat.size > 16 * 1024 * 1024) throw new Error('bindings exceed the registry request budget');
    return new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(await handle.readFile());
  } finally { await handle.close(); }
}

export async function register({ cwd = process.cwd(), registry = process.env.DESEN_REGISTRY, token = process.env.DESEN_REGISTRY_TOKEN, fetcher = fetch, runner = rust, bindings, given } = {}) {
  const url = registryUrl(registry);
  if (!token || /[\u0000-\u0020\u007f]/u.test(token)) throw new Error('set DESEN_REGISTRY_TOKEN to register this app build');
  let bindingPath = bindings ? resolve(cwd, bindings) : undefined;
  if (!bindingPath) {
    try { bindingPath = bindingFolder(await folder(given, cwd)); }
    catch (error) {
      if (given || error.code !== 'DESEN_NO_PACKAGE') throw error;
      const legacy = join(cwd, 'desen', 'bindings.json');
      if (!(await exists(legacy))) throw error;
      bindingPath = legacy;
    }
  }
  const text = await regularText(bindingPath), identity = bindingIdentity(text);
  if (given) {
    const selected = await folder(given, cwd), stat = await lstat(selected);
    if (!stat.isDirectory() || stat.isSymbolicLink()) throw new Error('selected package must be an ordinary directory');
    const prepared = await runner({ operation: 'bindings', ...(await filesOf(selected)) });
    if (prepared.exit !== 0) throw new Error('selected package failed verification');
    if (prepared.identity !== identity) throw new Error('bindings package identity differs from the selected source');
  }
  const engine = (await runner({ operation: 'version' })).version;
  const body = JSON.stringify({ identity, engine, bindings: text });
  const result = await request(new URL('v1/builds', url), fetcher, { method: 'POST', headers: { 'Content-Type': 'application/json', Authorization: `Bearer ${token}` }, body });
  const hash = createHash('sha256').update(text).digest('hex');
  if (result.identity !== identity || result.engine !== engine || result.bindingsHash !== hash) throw new Error('registration metadata does not match this app build');
  return result;
}

function equalFiles(a, b) {
  return Object.keys(a).length === Object.keys(b).length && Object.entries(a).every(([path, bytes]) => b[path] === bytes);
}

async function unchanged(dir, files) {
  const stat = await lstat(dir);
  if (!stat.isDirectory() || stat.isSymbolicLink()) throw new Error('existing package must be an ordinary directory');
  const current = await filesOf(dir);
  if (current.notRegular.length || !equalFiles(current.files, files)) throw new Error('local package changes are preserved; restore the published copy before pulling');
  async function hidden(directory) {
    for (const entry of await readdir(directory, { withFileTypes: true })) {
      if (entry.name.startsWith('.')) throw new Error('local hidden package files are preserved; move them outside the package before pulling');
      if (entry.isDirectory()) await hidden(join(directory, entry.name));
    }
  }
  await hidden(dir);
}

async function stageFiles(staging, files) {
  await mkdir(staging);
  for (const [path, encoded] of Object.entries(files)) {
    const target = join(staging, path);
    await mkdir(dirname(target), { recursive: true });
    await writeFile(target, Buffer.from(encoded, 'base64'), { flag: 'wx' });
  }
}

// The old directory remains recoverable until every replacement file has
// been claimed exclusively. Bindings are read again before committing.
export async function updatePull(staging, destination, previous, bindingPath, bindingText) {
  const directory = await realpath(destination), working = await realpath(process.cwd());
  const current = relative(directory, working);
  if (!isAbsolute(current) && current !== '..' && !current.startsWith(`..${sep}`)) {
    throw new Error('cannot replace the process working directory or its ancestor; run from the parent repository using --package to select the source');
  }
  const backup = join(dirname(destination), `.${basename(destination)}-backup-${randomUUID()}`);
  await unchanged(destination, previous);
  if (await regularText(bindingPath) !== bindingText) throw new Error('bindings changed during pull; retry after registering them');
  await rename(destination, backup);
  const directories = [], installed = [];
  try {
    await unchanged(backup, previous);
    if (await regularText(bindingPath) !== bindingText) throw new Error('bindings changed during pull; retry after registering them');
    await mkdir(destination); directories.push(destination);
    const staged = await filesOf(staging), made = new Set([destination]);
    if (staged.notRegular.length) throw new Error('staged package contains a nonregular file');
    for (const path of Object.keys(staged.files)) {
      const parts = path.split('/');
      for (let i = 1; i < parts.length; i++) {
        const directory = join(destination, ...parts.slice(0, i));
        if (!made.has(directory)) { await mkdir(directory); directories.push(directory); made.add(directory); }
      }
      const source = join(staging, path), target = join(destination, path);
      const stat = await lstat(source); await link(source, target);
      installed.push({ path: target, stat, bytes: Buffer.from(staged.files[path], 'base64') });
    }
    if (await regularText(bindingPath) !== bindingText) throw new Error('bindings changed during pull; retry after registering them');
    await unchanged(backup, previous);
    await unchanged(destination, staged.files);
  } catch (error) {
    for (const file of installed.reverse()) {
      const stat = await lstat(file.path).catch(() => null);
      if (stat?.dev === file.stat.dev && stat?.ino === file.stat.ino) {
        const bytes = await readFile(file.path).catch(() => null);
        if (bytes?.equals(file.bytes)) await unlink(file.path).catch(() => {});
      }
    }
    for (const directory of directories.reverse()) await rmdir(directory).catch(() => {});
    if (!(await exists(destination))) await rename(backup, destination);
    else error.message += `; previous package retained at ${backup}`;
    throw error;
  }
  await rm(backup, { recursive: true });
}

async function pullFolder(identity, given, cwd, runner, discovered) {
  if (given) {
    const selected = await folder(given, cwd);
    if (await exists(selected)) {
      const stat = await lstat(selected);
      if (!stat.isDirectory() || stat.isSymbolicLink()) throw new Error('selected package must be an ordinary directory');
    }
    return selected;
  }
  const primary = await exists(join(cwd, 'package.dsn')) ? cwd : join(cwd, 'desen.package');
  const [owner, name] = identity.split('/'), matches = [];
  const candidates = new Set([primary, discovered, join(cwd, 'desen', owner, name, 'desen.package'), join(cwd, 'desen', `${name}.desen`)]);
  for (const candidate of candidates) {
    if (!candidate || !(await exists(candidate))) continue;
    const stat = await lstat(candidate);
    if (!stat.isDirectory() || stat.isSymbolicLink()) throw new Error('existing package must be an ordinary directory');
    const prepared = await runner({ operation: 'bindings', ...(await filesOf(candidate)) });
    if (prepared.exit !== 0) throw new Error('existing package failed verification; its files are preserved');
    if (prepared.identity === identity) matches.push(candidate);
    else if (candidate === primary) throw new Error('existing source has a different package identity; select another target with --package');
  }
  if (matches.length > 1) throw new Error('ambiguous existing package copies; select one with --package; their files are preserved');
  return matches[0] ?? primary;
}

export async function pull(identity, { cwd = process.cwd(), registry = process.env.DESEN_REGISTRY, fetcher = fetch, runner = rust, bindings, given } = {}) {
  const url = registryUrl(registry);
  let destination, bindingPath = bindings ? resolve(cwd, bindings) : undefined;
  if (!identity && !bindingPath) {
    destination = await folder(given, cwd);
    bindingPath = bindingFolder(destination);
  }
  if (!identity && bindingPath && await exists(bindingPath)) identity = bindingIdentity(await regularText(bindingPath));
  if (!/^[a-z0-9]+(?:-[a-z0-9]+)*\/[a-z0-9]+(?:-[a-z0-9]+)*$/u.test(identity ?? '')) throw new Error('first pull needs owner/name');
  destination = await pullFolder(identity, given, cwd, runner, destination);
  bindingPath ??= bindingFolder(destination);
  const hasBindings = await exists(bindingPath);
  const bindingText = hasBindings ? await regularText(bindingPath) : undefined;
  if (hasBindings) {
    const registered = bindingIdentity(bindingText);
    if (identity && identity !== registered) throw new Error('given package identity differs from existing bindings');
    identity = registered;
  }
  const bindingRelative = relative(destination, bindingPath);
  if (bindingRelative !== '..' && !bindingRelative.startsWith(`..${sep}`) && !isAbsolute(bindingRelative)) throw new Error('bindings must remain outside the published package');
  const existing = await exists(destination);
  if (existing !== hasBindings) throw new Error('existing package and bindings must both be present; their files are preserved');
  let previous;
  if (existing) {
    const current = await filesOf(destination);
    const prepared = await runner({ operation: 'bindings', ...current });
    if (prepared.exit !== 0 || prepared.identity !== identity) throw new Error('local package changes are preserved; existing package failed verification');
    const endpoint = new URL(`v1/packages/${identity}`, url); endpoint.searchParams.set('version', prepared.version);
    const pinned = await request(endpoint, fetcher);
    previous = (await verify(pinned, identity, runner)).files;
    await unchanged(destination, previous);
  }
  const engine = (await runner({ operation: 'version' })).version;
  const publication = existing
    ? await request(new URL('v1/releases', url), fetcher, { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify({ identity, engine, bindingsHash: createHash('sha256').update(bindingText).digest('hex') }) })
    : await request(new URL(`v1/packages/${identity}`, url), fetcher);
  const { files, prepared } = await verify(publication, identity, runner);
  if (existing) {
    const checked = await runner({ operation: 'check', files, bindings: bindingText });
    if (checked.exit !== 0) throw new Error('released package failed the local deploy check; existing files are preserved');
  }
  if (existing && equalFiles(files, previous)) return { identity, version: publication.version, destination, bindings: bindingPath };
  const parent = dirname(destination);
  if (await exists(parent) && !(await lstat(parent)).isDirectory()) throw new Error('package parent must be an ordinary directory');
  await mkdir(parent, { recursive: true }); await mkdir(dirname(bindingPath), { recursive: true });
  const lockPath = join(parent, `.${basename(destination)}.pull-lock`);
  const lock = await open(lockPath, 'wx');
  const staging = join(parent, `pending-${randomUUID()}`), bindingTemp = join(dirname(bindingPath), `pending-${randomUUID()}.json`);
  try {
    await stageFiles(staging, files);
    if (existing) await updatePull(staging, destination, previous, bindingPath, bindingText);
    else {
      await writeFile(bindingTemp, `${JSON.stringify(prepared.bindings, null, 2)}\n`, { flag: 'wx' });
      if (await exists(destination) || await exists(bindingPath)) throw new Error('pull destination was created by another operation');
      await installPull(staging, bindingTemp, destination, bindingPath, Object.keys(files));
    }
  } finally {
    await rm(staging, { force: true, recursive: true }); await rm(bindingTemp, { force: true });
    await lock.close(); await unlink(lockPath);
  }
  return { identity, version: publication.version, destination, bindings: bindingPath };
}

export async function main(args, { cwd = process.cwd(), out = console.log, err = console.error } = {}) {
  if (args[0] === '--version') { out(`desen ${(await rust({ operation: 'version' })).version}`); return 0; }
  const command = args.shift();
  if (!command || ['help', '--help'].includes(command)) { out('usage: desen check|fmt [--package dir] | pull [owner/name] [--package dir] [--registry URL] [--bindings file] | register [--package dir] [--registry URL] [--bindings file] | run [--package dir] [--bindings file] [--port N]'); return 0; }
  if (command === 'run') return (await import('./run.mjs')).mainRun(args, { cwd, out, err });
  if (command === 'pull' || command === 'register') {
    const identity = command === 'pull' && args[0] && !args[0].startsWith('-') ? args.shift() : undefined;
    const options = new Map();
    while (args.length) {
      const option = args.shift();
      if (!['--bindings', '--registry', '--package'].includes(option)) { err(`desen ${command}: invalid arguments`); return 2; }
      if (options.has(option)) { err(`desen: ${option} may be given once`); return 2; }
      const value = args.shift();
      if (!value || value.startsWith('-')) { err(`desen: ${option} needs ${option === '--registry' ? 'a URL' : option === '--package' ? 'a package directory' : 'a file'}`); return 2; }
      options.set(option, value);
    }
    const bindings = options.get('--bindings'), registry = options.get('--registry'), given = options.get('--package');
    if (command === 'register') { const result = await register({ cwd, bindings, registry, given }); out(`${result.identity} registered for engine ${result.engine}`); return 0; }
    const result = await pull(identity, { cwd, bindings, registry, given }); out(`${result.identity}@${result.version} → ${relative(cwd, result.destination)}`); return 0;
  }
  if (!['check', 'fmt'].includes(command)) { err(`desen: command ${command} is not implemented`); return 2; }
  let given, format = 'text', bindings;
  while (args.length) {
    const arg = args.shift();
    if (arg === '--package') given = args.shift();
    else if (arg === '--format' && command === 'check') format = args.shift();
    else if (arg === '--bindings' && command === 'check') bindings = args.shift();
    else if (!arg.startsWith('-') && !given) given = arg;
    else { err('desen: invalid arguments'); return 2; }
  }
  if (!['text', 'json'].includes(format)) { err('desen: invalid output format'); return 2; }
  const dir = await folder(given, cwd), input = await filesOf(dir);
  const result = await rust({ operation: command, ...input, ...(bindings ? { bindings: await readFile(resolve(cwd, bindings), 'utf8') } : {}) });
  if (result.error) { err(result.error); return result.exit; }
  const prefix = relative(cwd, dir).replaceAll('\\', '/');
  if (command === 'check' && format === 'json') out(JSON.stringify(result.diagnostics));
  else for (const diagnostic of result.diagnostics ?? []) out(diagnosticLine(diagnostic, prefix ? `${prefix}/` : ''));
  for (const [path, encoded] of Object.entries(result.files ?? {})) {
    const target = join(dir, path); if (!(await lstat(target)).isFile()) throw new Error('formatted path is no longer a regular file');
    const handle = await open(target, constants.O_WRONLY | constants.O_NOFOLLOW);
    try { if (!(await handle.stat()).isFile()) throw new Error('formatted path is no longer a regular file'); await handle.truncate(); await handle.writeFile(Buffer.from(encoded, 'base64')); }
    finally { await handle.close(); }
    out(prefix ? `${prefix}/${path}` : path);
  }
  return result.exit;
}
