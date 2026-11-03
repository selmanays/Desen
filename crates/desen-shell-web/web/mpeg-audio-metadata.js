// Sparse structural collector only. Rust revalidates every actual header.
// One 64 KiB read cache; retained prefixes are copied, encoded audio is not.
export async function collectMpegSnapshot(blob, read) {
  const spans = []; let cache = null, cacheAt = 0;
  const fixed = async (at, count) => {
    if (!Number.isSafeInteger(at) || at < 0 || at + count > blob.size) throw Error('truncated MPEG metadata');
    if (!cache || at < cacheAt || at + count > cacheAt + cache.length) {
      cacheAt = at; cache = await read(at, Math.min(65_536, blob.size - at));
    }
    return cache.subarray(at - cacheAt, at - cacheAt + count);
  };
  const keep = (offset, bytes) => spans.push({ offset, bytes: new Uint8Array(bytes) });
  const has = (b, text) => text.split('').every((char, index) => b[index] === char.charCodeAt(0));
  const tagSize = b => {
    if ([...b.subarray(6)].some(byte => byte & 128)) throw Error('invalid ID3 extent');
    return b.subarray(6).reduce((size, byte) => size * 128 + byte, 0);
  };
  const tag = async at => {
    const h = new Uint8Array(await fixed(at, 10));
    if (!has(h, 'ID3') || ![2, 3, 4].includes(h[3])) throw Error('unsupported ID3 header');
    keep(at, h); const footer = h[3] === 4 && (h[5] & 16) !== 0;
    const end = at + 10 + tagSize(h) + (footer ? 10 : 0);
    if (!Number.isSafeInteger(end) || end > blob.size) throw Error('ID3 extent beyond source');
    if (footer) keep(end - 10, await fixed(end - 10, 10));
    return end;
  };
  let start = 0, end = blob.size;
  for (let n = 0; ; n++) {
    if (end - start < 4) throw Error('missing MPEG frames');
    if (!has(await fixed(start, 3), 'ID3')) break;
    if (n === 64) throw Error('ID3 tag count');
    start = await tag(start);
  }
  if (end >= 128) {
    const h = await fixed(end - 128, 3); keep(end - 128, h);
    if (has(h, 'TAG')) end -= 128;
  }
  for (let n = 0; end - start >= 10; n++) {
    const footer = new Uint8Array(await fixed(end - 10, 10)); keep(end - 10, footer);
    if (!has(footer, '3DI')) break;
    if (n === 64 || footer[3] !== 4 || (footer[5] & 16) === 0) throw Error('invalid appended ID3');
    const at = end - 20 - tagSize(footer);
    if (at < start || await tag(at) !== end) throw Error('appended ID3 extent');
    end = at;
  }
  if (start >= end) throw Error('missing MPEG frames');
  // Preserve the actual first header as an envelope consistency witness.
  keep(start, await fixed(start, 4));
  // Only ID3/envelope probes are positioned spans; audio frames are packed.
  spans.sort((a, b) => a.offset - b.offset);
  const merged = [];
  for (const span of spans) {
    const last = merged.at(-1);
    if (!last || span.offset > last.offset + last.bytes.length) { merged.push(span); continue; }
    const offset = span.offset - last.offset;
    const length = Math.max(last.bytes.length, offset + span.bytes.length);
    const bytes = new Uint8Array(length); bytes.set(last.bytes); bytes.set(span.bytes, offset); last.bytes = bytes;
  }
  const MAX_METADATA = 16 * 1024 * 1024;
  const metadataBytes = merged.reduce((n, span) => n + span.bytes.length, 0);
  const chunks = []; const capacity = Math.floor(65_536 / 6) * 6;
  let block = null, used = 0, packedBytes = 0;
  const append = b => {
    if (metadataBytes + packedBytes + 6 > MAX_METADATA) throw Error('media metadata capacity');
    if (!block || used === block.length) {
      if (block) chunks.push(block);
      const remaining = Math.floor((MAX_METADATA - metadataBytes - packedBytes) / 6) * 6;
      block = new Uint8Array(Math.min(capacity, remaining)); used = 0;
    }
    block.set(b.subarray(0, 4), used);
    const side = (b[1] & 1) === 0 ? 6 : 4;
    block[used + 4] = b[side]; block[used + 5] = b[side + 1];
    used += 6; packedBytes += 6;
  };
  for (let at = start; at < end;) {
    const b = await fixed(at, 8);
    const version = (b[1] >> 3) & 3, layer = (b[1] >> 1) & 3;
    const bitrate = b[2] >> 4, sample = (b[2] >> 2) & 3;
    if (b[0] !== 255 || (b[1] & 224) !== 224 || version === 1 || layer !== 1
        || bitrate === 0 || bitrate === 15 || sample === 3) throw Error('invalid MPEG frame header');
    const rate = [44_100, 48_000, 32_000][sample] / (version === 3 ? 1 : version === 2 ? 2 : 4);
    const high = [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320];
    const low = [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160];
    const length = Math.floor((version === 3 ? 144_000 : 72_000) * (version === 3 ? high : low)[bitrate] / rate)
        + ((b[2] >> 1) & 1);
    if (at + length > end) throw Error('truncated MPEG encoded frame');
    append(b);
    at += length;
  }
  if (block) chunks.push(block.subarray(0, used));
  const encoded = new Uint8Array(16 + merged.length * 12 + metadataBytes + packedBytes);
  const view = new DataView(encoded.buffer);
  encoded.set([0x44, 0x53, 0x4d, 0x32]); view.setBigUint64(4, BigInt(blob.size), true);
  view.setUint32(12, merged.length, true);
  let cursor = 16;
  for (const span of merged) {
    view.setBigUint64(cursor, BigInt(span.offset), true); view.setUint32(cursor + 8, span.bytes.length, true);
    encoded.set(span.bytes, cursor + 12); cursor += 12 + span.bytes.length;
  }
  for (const chunk of chunks) { encoded.set(chunk, cursor); cursor += chunk.length; }
  chunks.length = 0; block = null; cache = null;
  return encoded;
}
