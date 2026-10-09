// Run: node crates/desen-shell-web/web/tests/cursor.test.mjs
import { strictEqual, match } from 'node:assert/strict';

globalThis.window = globalThis;
globalThis.devicePixelRatio = 2;
globalThis.ImageData = class { constructor(pixels, width, height) { Object.assign(this, { pixels, width, height }); } };
globalThis.document = {
  createElement() {
    return {
      width: 0, height: 0,
      getContext: () => ({ putImageData() {}, drawImage() {} }),
      toDataURL() { return `data:image/png;${this.width}x${this.height}`; },
    };
  },
};
const { WebShell } = await import('../desen.js');
const image = { width: 48, height: 48, hotspot: { x: 24, y: 24 }, pixels: new Uint8Array(48 * 48 * 4) };
let passed = 0;
function cursorStyle(acceptImageSet) {
  let cursor = 'ew-resize';
  return {
    get cursor() { return cursor; },
    set cursor(value) { if (acceptImageSet || !value.startsWith('image-set(')) cursor = value; },
  };
}
for (const supported of [false, true]) {
  const style = cursorStyle(supported);
  WebShell.prototype.setCursor.call({ canvas: { style } }, { kind: 'rotate', image });
  if (supported) match(style.cursor, /image-set\(url\("data:image\/png;48x48"\) 2x\) 12 12, default/);
  else strictEqual(style.cursor, 'url("data:image/png;24x24") 12 12, default');
  passed++;
}
const style = cursorStyle(true);
WebShell.prototype.setCursor.call({ canvas: { style } }, { kind: 'pointer' });
strictEqual(style.cursor, 'pointer');
passed++;
WebShell.prototype.setCursor.call({ canvas: { style } }, { kind: 'rotate' });
strictEqual(style.cursor, 'default');
passed++;
console.log(`cursor: ${passed} passed`);
