// Run: node crates/desen-shell-web/web/tests/keys.test.mjs

import { strictEqual } from 'node:assert/strict';

import { keyName, keyText, modifiersOf, physicalName } from '../keys.js';

const press = (key, code, extra = {}) => ({ key, code, shift: false, alt: false, altGraph: false, ...extra });
const NONE = { shift: false, alt: false, ctrl: false, cmd: false };
let passed = 0;
const check = (actual, expected, label) => {
  strictEqual(actual, expected, label);
  passed++;
};

// Named keys and keys never sent.
check(keyName(press('Enter', 'NumpadEnter')), 'Enter');
check(keyName(press(' ', 'Space')), 'Space');
check(keyName(press('Control', 'ControlLeft')), 'Ctrl');
check(keyName(press('Meta', 'MetaRight')), 'Cmd');
check(keyName(press('ContextMenu', 'ContextMenu')), 'Menu');
check(keyName(press('F12', 'F12')), 'F12');
for (const key of ['F13', 'CapsLock', 'NumLock', 'Dead', 'Process', 'Unidentified', 'AltGraph', 'MediaPlayPause']) {
  check(keyName(press(key, '')), null, key);
}

// Characters: lowercase, plus, the unmodified character of the layout.
check(keyName(press('a', 'KeyA')), 'a');
check(keyName(press('A', 'KeyA', { shift: true })), 'a');
check(keyName(press('Ş', 'Semicolon', { shift: true })), 'ş');
check(keyName(press('+', 'NumpadAdd')), 'plus');
check(keyName(press('!', 'Digit1', { shift: true })), '1');
check(keyName(press('å', 'KeyA', { alt: true })), 'a');
check(keyName(press('@', 'KeyQ', { altGraph: true })), 'q');
check(keyName(press('İ', 'Quote', { shift: true })), 'i');
check(keyName(press('1', 'Digit1', { shift: true }), new Map([['Digit1', '&']])), '&');
check(keyName(press('ф', 'KeyA')), 'ф');
check(keyName(press('👍🏽', '')), '👍🏽');
check(keyName(press('ab', '')), null);

// Physical names.
check(physicalName('KeyZ'), 'z');
check(physicalName('Numpad7'), '7');
check(physicalName('Quote'), "'");
check(physicalName('IntlBackslash'), null);

// Text.
check(keyText({ key: 'A', name: 'a', modifiers: { ...NONE, shift: true }, os: 'windows' }), 'A');
check(keyText({ key: 'a', name: 'a', modifiers: { ...NONE, ctrl: true }, os: 'windows' }), null);
check(keyText({ key: 'a', name: 'a', modifiers: { ...NONE, alt: true }, os: 'windows' }), null);
check(keyText({ key: 'å', name: 'a', modifiers: { ...NONE, alt: true }, os: 'macos' }), 'å');
check(keyText({ key: ' ', name: 'Space', modifiers: NONE, os: 'linux' }), ' ');
check(keyText({ key: 'Enter', name: 'Enter', modifiers: NONE, os: 'linux' }), null);

// AltGr is neither ctrl nor alt.
const altGr = { shiftKey: false, altKey: true, ctrlKey: true, metaKey: false, getModifierState: (m) => m === 'AltGraph' };
const m = modifiersOf(altGr);
check(m.ctrl || m.alt, false, 'AltGr');

console.log(`keys: ${passed} passed`);
