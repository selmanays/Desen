import { collectMpegSnapshot } from './mpeg-audio-metadata.js';
import { collectFlacMetadata } from './flac-metadata.js';

// Collect bounded structural bytes; the reusable Rust shell validates them.
// Encoded samples stay in the same immutable Blob/File. No full-media clone.
const MAX_METADATA = 16 * 1024 * 1024;
const MAX_RANGES = 65_536;

export async function admitMediaBlob(engine, blob, { isCurrent = () => true } = {}) {
  if (!(blob instanceof Blob) || !Number.isSafeInteger(blob.size) || blob.size < 12
      || typeof engine.admitMedia !== 'function') throw Error('media admission is unavailable');
  const current = () => {
    if (!isCurrent()) throw new DOMException('media source retired', 'AbortError');
  };
  let total = 0;
  const spans = [];
  const read = async (start, length) => {
    current();
    if (!Number.isSafeInteger(start) || !Number.isSafeInteger(length) || start < 0 || length < 0
        || start + length > blob.size || length > MAX_METADATA) throw Error('media metadata extent');
    const bytes = new Uint8Array(await blob.slice(start, start + length).arrayBuffer());
    current();
    if (bytes.length !== length) throw Error('media source changed during admission');
    return bytes;
  };
  const keep = (offset, bytes) => {
    total += bytes.length;
    if (total > MAX_METADATA || spans.length >= MAX_RANGES) throw Error('media metadata capacity');
    spans.push({ offset, bytes });
  };
  const text = (bytes, at) => String.fromCharCode(...bytes.subarray(at, at + 4));
  const u32 = (bytes, at, little = false) => new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength).getUint32(at, little);
  const first = await read(0, 12);
  if (text(first, 0).startsWith('ID3') || first[0] === 255 && (first[1] & 224) === 224) {
    const snapshot = await collectMpegSnapshot(blob, read);
    current();
    const result = await engine.admitMedia(snapshot);
    current();
    return admittedView(blob, result);
  } else if (text(first, 0) === 'fLaC') {
    for (const span of await collectFlacMetadata(blob, read)) keep(span.offset, span.bytes);
  } else if (text(first, 0) === 'RIFF') {
    keep(0, first);
    for (let at = 12; at < blob.size;) {
      const header = await read(at, 8), size = u32(header, 4, true), end = at + 8 + size + size % 2;
      if (!Number.isSafeInteger(end) || end > blob.size) throw Error('media WAVE chunk extent');
      if (text(header, 0) === 'fmt ') {
        if (size > 40) throw Error('unsupported WAVE format metadata');
        keep(at, await read(at, 8 + size));
      } else keep(at, header);
      at = end;
    }
  } else {
    for (let at = 0; at < blob.size;) {
      const header = await read(at, Math.min(16, blob.size - at));
      if (header.length < 8) throw Error('trailing media bytes');
      const kind = text(header, 4); let size = u32(header, 0), head = 8;
      if (size === 1) {
        if (header.length < 16) throw Error('short extended media box');
        const big = new DataView(header.buffer, header.byteOffset).getBigUint64(8, false);
        if (big > BigInt(Number.MAX_SAFE_INTEGER)) throw Error('media box exceeds exact browser offsets');
        size = Number(big); head = 16;
      } else if (size === 0) size = blob.size - at;
      const end = at + size;
      if (size < head || !Number.isSafeInteger(end) || end > blob.size) throw Error('media box extent');
      if (kind === 'moov' || kind === 'ftyp') {
        if (size > MAX_METADATA - total) throw Error('media metadata capacity');
        keep(at, await read(at, size));
      } else keep(at, header.subarray(0, head));
      at = end;
    }
  }
  current();
  const encoded = new Uint8Array(16 + spans.length * 12 + total), view = new DataView(encoded.buffer);
  encoded.set([0x44, 0x53, 0x4d, 0x31]); view.setBigUint64(4, BigInt(blob.size), true);
  view.setUint32(12, spans.length, true);
  let at = 16;
  for (const span of spans) {
    view.setBigUint64(at, BigInt(span.offset), true); view.setUint32(at + 8, span.bytes.length, true);
    encoded.set(span.bytes, at + 12); at += 12 + span.bytes.length;
  }
  // Drop JS structural views before entering the worker. Its owned binary
  // buffer is transferred, then copied once into Wasm for a borrowed parse.
  spans.length = 0;
  const result = await engine.admitMedia(encoded);
  current();
  return admittedView(blob, result);
}

function admittedView(blob, result) {
  if (result?.ok !== true || !['video/mp4', 'audio/mp4', 'video/quicktime', 'audio/wav', 'audio/mpeg', 'audio/flac'].includes(result.mimeType)) {
    throw Error(result?.error ?? 'unsupported or non-self-contained media');
  }
  if (!Number.isSafeInteger(result.start) || !Number.isSafeInteger(result.end)
      || result.start < 0 || result.end <= result.start || result.end > blob.size) throw Error('invalid admitted media window');
  // Metadata links never reach a decoder: slice is an immutable Blob view,
  // and native uses the same validated source-offset/length pair.
  if (!Array.isArray(result.prefix) || result.prefix.length > MAX_METADATA
      || result.prefix.some(b => !Number.isInteger(b) || b < 0 || b > 255)) throw Error('invalid admitted source prefix');
  const audio = blob.slice(result.start, result.end, result.mimeType);
  return result.prefix.length === 0 ? audio : new Blob([Uint8Array.from(result.prefix), audio], { type: result.mimeType });
}
