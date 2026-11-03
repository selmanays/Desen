// Collect real FLAC metadata and the first frame header only. Audio subframe
// bytes remain in the actual immutable source and never enter Wasm/Core.
export async function collectFlacMetadata(blob, read) {
  const MAX_METADATA = 16 * 1024 * 1024, MAX_RANGES = 65_536;
  const spans = []; let total = 0;
  const keep = (offset, bytes) => {
    total += bytes.length;
    if (total > MAX_METADATA || spans.length >= MAX_RANGES) throw Error('media metadata capacity');
    spans.push({ offset, bytes });
  };
  keep(0, await read(0, 4)); let at = 4;
  for (;;) {
    const h = await read(at, 4); const kind = h[0] & 127;
    const length = h[1] * 65_536 + h[2] * 256 + h[3], end = at + 4 + length;
    if (!Number.isSafeInteger(end) || end > blob.size || kind > 6) throw Error('unsupported FLAC metadata extent/type');
    const wanted = kind === 2 ? Math.min(length, 4) : length;
    if (4 + wanted > MAX_METADATA - total) throw Error('media metadata capacity');
    const bytes = new Uint8Array(4 + wanted); bytes.set(h);
    if (wanted) bytes.set(await read(at + 4, wanted), 4);
    keep(at, bytes); at = end;
    if (h[0] & 128) break;
  }
  // Parse the variable header extent to avoid accidentally copying any audio
  // payload as a convenient fixed 16-byte "header". Rust checks all fields/CRC.
  const start = at, header = [];
  const byte = async () => { const b = (await read(at, 1))[0]; at += 1; header.push(b); return b; };
  await byte(); await byte(); const blockRate = await byte(); await byte();
  const code = await byte(); let leading = 0;
  for (let mask = 128; mask && (code & mask); mask >>= 1) leading++;
  if (leading === 1 || leading > 7) throw Error('invalid FLAC coded number');
  for (let i = 1; i < leading; i++) await byte();
  const block = blockRate >> 4, rate = blockRate & 15;
  if (block === 6) await byte();
  else if (block === 7) { await byte(); await byte(); }
  if (rate === 12) await byte();
  else if (rate === 13 || rate === 14) { await byte(); await byte(); }
  await byte(); keep(start, Uint8Array.from(header));
  return spans;
}
