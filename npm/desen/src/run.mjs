import { createServer } from 'node:http';
import { constants } from 'node:fs';
import { lstat, open, readFile, readdir, realpath } from 'node:fs/promises';
import { isAbsolute, join, relative, resolve, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { folder, bindingFolder, filesOf, rust } from './cli.mjs';

const web = fileURLToPath(new URL('../web/', import.meta.url));
const usage = 'desen run [--package dir] [--bindings file] [--port N]';
class UsageError extends Error {}

async function selectedPath(path, cwd) {
  const local = relative(cwd, path);
  if (!isAbsolute(local) && local !== '..' && !local.startsWith(`..${sep}`)) {
    let current = cwd;
    for (const part of local.split(sep).filter(Boolean)) {
      current = join(current, part);
      if ((await lstat(current)).isSymbolicLink()) throw new Error('selected path contains a symbolic link');
    }
  } else if ((await lstat(path)).isSymbolicLink()) throw new Error('selected path is a symbolic link');
  return realpath(path);
}

async function bindingBytes(path) {
  if (await realpath(path) !== path) throw new Error('bindings path changed or contains a symbolic link');
  const handle = await open(path, constants.O_RDONLY | constants.O_NOFOLLOW);
  try {
    const stat = await handle.stat();
    if (!stat.isFile() || stat.size > 64 * 1024 * 1024) throw new Error('bindings must be a regular file within the file size limit');
    return await handle.readFile();
  } finally { await handle.close(); }
}

async function packageArchive(directory) {
  if ((await lstat(directory)).isSymbolicLink() || await realpath(directory) !== directory) throw new Error('selected package directory changed or contains a symbolic link');
  const input = await filesOf(directory);
  const checked = await rust({ operation: 'check', ...input });
  if (checked.exit !== 0 || input.notRegular.length) {
    const diagnostics = (checked.diagnostics ?? []).filter((d) => d.severity === 'error')
      .map((d) => `${d.file}:${d.line}:${d.column}: ${d.code} ${d.message}`);
    throw new Error(checked.error ?? (diagnostics.join('\n') || 'package must contain regular files'));
  }
  const chunks = [Buffer.from('DSNPKG1\n')];
  for (const path of Object.keys(input.files).sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)))) {
    const bytes = Buffer.from(input.files[path], 'base64'), length = Buffer.alloc(8);
    length.writeBigUInt64BE(BigInt(bytes.length));
    chunks.push(Buffer.from(`${path}\0`), length, bytes);
  }
  return Buffer.concat(chunks);
}

export async function startRun({ cwd = process.cwd(), given, bindings, port = 8000, err = console.error } = {}) {
  cwd = await realpath(cwd);
  let directory;
  try { directory = await folder(given, cwd); }
  catch (error) { throw new UsageError(error.message); }
  try {
    directory = await selectedPath(directory, cwd);
    if (!(await lstat(directory)).isDirectory()) throw new UsageError('the selected package must be a directory');
  } catch (error) {
    if (error.code === 'ENOENT' || error.code === 'ENOTDIR') throw new UsageError('the selected package directory does not exist');
    throw error;
  }
  await packageArchive(directory);
  const selectedBinding = bindings === undefined ? bindingFolder(directory) : resolve(cwd, bindings);
  async function findBinding() {
    try { return await selectedPath(selectedBinding, cwd); }
    catch (error) {
      if (error.code !== 'ENOENT') throw error;
      if (bindings !== undefined) throw new UsageError('the selected bindings file does not exist');
    }
  }
  let bindingPath = await findBinding();
  if (bindingPath) {
    try { await bindingBytes(bindingPath); }
    catch (error) {
      if (error.code !== 'ENOENT') throw error;
      if (bindings !== undefined) throw new UsageError('the selected bindings file does not exist');
      bindingPath = undefined;
    }
  }
  const assets = new Map();
  for (const entry of await readdir(web, { withFileTypes: true })) {
    if (entry.name === 'index.html' || entry.name.endsWith('.js') || entry.name === 'desen_shell_web.wasm') {
      if (!entry.isFile()) throw new Error('installed web runtime must contain regular files');
      assets.set(`/${entry.name}`, await readFile(join(web, entry.name)));
    }
  }
  if (!assets.has('/index.html') || !assets.has('/desen.js') || !assets.has('/desen_shell_web.wasm')) throw new Error('installed web runtime is incomplete');
  let origin;
  const server = createServer({ maxHeaderSize: 16 * 1024 }, async (request, response) => {
    const send = (status, type, bytes, extra = {}) => {
      response.writeHead(status, { 'Content-Type': type, 'Content-Length': bytes.length, 'Cache-Control': 'no-store', 'X-Content-Type-Options': 'nosniff', ...extra });
      response.end(request.method === 'HEAD' ? undefined : bytes);
    };
    if (request.headers.host !== new URL(origin).host || (request.headers.origin && request.headers.origin !== origin)
      || request.headers['sec-fetch-site'] === 'cross-site') { send(403, 'text/plain; charset=utf-8', Buffer.from('Forbidden')); return; }
    if (!['GET', 'HEAD'].includes(request.method)) { send(405, 'text/plain; charset=utf-8', Buffer.from('Method not allowed'), { Allow: 'GET, HEAD' }); return; }
    try {
      const url = new URL(request.url, origin);
      if (url.origin !== origin) { send(403, 'text/plain; charset=utf-8', Buffer.from('Forbidden')); return; }
      if (['/', '/index.html'].includes(url.pathname)) {
        const currentBinding = await findBinding();
        const configured = new URL(url);
        configured.searchParams.set('package', '/app.dsnpkg');
        configured.searchParams.set('wasm', '/desen_shell_web.wasm');
        configured.searchParams.set('fallback', '0');
        if (currentBinding) configured.searchParams.set('bindings', '/bindings.json');
        else configured.searchParams.delete('bindings');
        if (configured.search !== url.search) { send(302, 'text/plain; charset=utf-8', Buffer.alloc(0), { Location: configured.pathname + configured.search }); return; }
        send(200, 'text/html; charset=utf-8', assets.get('/index.html')); return;
      }
      if (url.pathname === '/app.dsnpkg') { send(200, 'application/octet-stream', await packageArchive(directory)); return; }
      if (url.pathname === '/bindings.json') {
        const currentBinding = await findBinding();
        if (currentBinding) { send(200, 'application/json', await bindingBytes(currentBinding)); return; }
      }
      const bytes = assets.get(url.pathname);
      if (bytes && url.pathname !== '/index.html') { send(200, url.pathname.endsWith('.wasm') ? 'application/wasm' : 'text/javascript; charset=utf-8', bytes); return; }
      send(404, 'text/plain; charset=utf-8', Buffer.from('Not found'));
    } catch (error) {
      err(`desen run: ${error.message}`);
      send(500, 'text/plain; charset=utf-8', Buffer.from('The selected design could not be loaded; see the terminal diagnostic.'));
    }
  });
  server.requestTimeout = 10000;
  server.headersTimeout = 10000;
  await new Promise((resolveListen, reject) => {
    server.once('error', reject);
    server.listen(port, '127.0.0.1', () => { server.off('error', reject); resolveListen(); });
  });
  origin = `http://127.0.0.1:${server.address().port}`;
  return { server, url: `${origin}/`, directory, bindings: bindingPath, close: () => new Promise((done, reject) => server.close((error) => error ? reject(error) : done())) };
}

export async function mainRun(args, { cwd = process.cwd(), out = console.log, err = console.error } = {}) {
  if (args.length === 1 && args[0] === '--help') { out(`usage: ${usage}`); return 0; }
  const options = new Map();
  while (args.length) {
    const option = args.shift(), value = args.shift();
    if (!['--package', '--bindings', '--port'].includes(option) || options.has(option) || !value || value.startsWith('-')) { err(`usage: ${usage}`); return 2; }
    options.set(option, value);
  }
  const port = options.has('--port') ? Number(options.get('--port')) : 8000;
  if (!/^\d+$/u.test(options.get('--port') ?? '8000') || !Number.isInteger(port) || port < 0 || port > 65535) { err('desen run: invalid port'); return 2; }
  try {
    const running = await startRun({ cwd, given: options.get('--package'), bindings: options.get('--bindings'), port, err });
    out(`Running ${relative(cwd, running.directory) || '.'} at ${running.url}`);
    return 0;
  } catch (error) {
    err(`desen run: ${error.message}`);
    return error instanceof UsageError ? 2 : 1;
  }
}
