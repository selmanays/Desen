// Keyboard naming for `key` inputs (spec 06 §6.2, 09 §4.4 item 5).
// Pure functions of KeyboardEvent fields so Node can test them.

// KeyboardEvent.key values that are named keys, including legacy spellings.
const NAMED = new Map([
  ['Enter', 'Enter'], ['Escape', 'Escape'], ['Esc', 'Escape'], ['Tab', 'Tab'], [' ', 'Space'],
  ['Spacebar', 'Space'], ['Backspace', 'Backspace'], ['Delete', 'Delete'], ['Del', 'Delete'],
  ['Insert', 'Insert'], ['ArrowUp', 'ArrowUp'], ['ArrowDown', 'ArrowDown'], ['ArrowLeft', 'ArrowLeft'],
  ['ArrowRight', 'ArrowRight'], ['Up', 'ArrowUp'], ['Down', 'ArrowDown'], ['Left', 'ArrowLeft'],
  ['Right', 'ArrowRight'], ['Home', 'Home'], ['End', 'End'], ['PageUp', 'PageUp'], ['PageDown', 'PageDown'],
  ['Shift', 'Shift'], ['Control', 'Ctrl'], ['Alt', 'Alt'], ['Meta', 'Cmd'], ['OS', 'Cmd'],
  ['ContextMenu', 'Menu'], ['Apps', 'Menu'],
]);
for (let i = 1; i <= 12; i++) NAMED.set(`F${i}`, `F${i}`);

// KeyboardEvent.code → the key's name on US-QWERTY.
const PHYSICAL = new Map([
  ['Minus', '-'], ['Equal', '='], ['BracketLeft', '['], ['BracketRight', ']'], ['Backslash', '\\'],
  ['Semicolon', ';'], ['Quote', "'"], ['Backquote', '`'], ['Comma', ','], ['Period', '.'], ['Slash', '/'],
  ['Space', 'Space'], ['Enter', 'Enter'], ['NumpadEnter', 'Enter'], ['Tab', 'Tab'], ['Escape', 'Escape'],
  ['Backspace', 'Backspace'], ['Delete', 'Delete'], ['Insert', 'Insert'], ['Home', 'Home'], ['End', 'End'],
  ['PageUp', 'PageUp'], ['PageDown', 'PageDown'], ['ArrowUp', 'ArrowUp'], ['ArrowDown', 'ArrowDown'],
  ['ArrowLeft', 'ArrowLeft'], ['ArrowRight', 'ArrowRight'], ['ShiftLeft', 'Shift'], ['ShiftRight', 'Shift'],
  ['ControlLeft', 'Ctrl'], ['ControlRight', 'Ctrl'], ['AltLeft', 'Alt'], ['AltRight', 'Alt'],
  ['MetaLeft', 'Cmd'], ['MetaRight', 'Cmd'], ['OSLeft', 'Cmd'], ['OSRight', 'Cmd'], ['ContextMenu', 'Menu'],
  ['NumpadDecimal', '.'], ['NumpadAdd', 'plus'], ['NumpadSubtract', '-'], ['NumpadMultiply', '*'],
  ['NumpadDivide', '/'], ['NumpadEqual', '='], ['NumpadComma', ','],
]);
for (let c = 97; c <= 122; c++) PHYSICAL.set(`Key${String.fromCharCode(c - 32)}`, String.fromCharCode(c));
for (let d = 0; d <= 9; d++) {
  PHYSICAL.set(`Digit${d}`, String(d));
  PHYSICAL.set(`Numpad${d}`, String(d));
}
for (let i = 1; i <= 12; i++) PHYSICAL.set(`F${i}`, `F${i}`);

const segmenter = typeof Intl !== 'undefined' && Intl.Segmenter ? new Intl.Segmenter() : null;

function isOneGrapheme(s) {
  if (s.length === 0) return false;
  if (segmenter) {
    const iterator = segmenter.segment(s)[Symbol.iterator]();
    iterator.next();
    return iterator.next().done === true;
  }
  return Array.from(s).length === 1;
}

// Unicode simple lowercase mapping for one grapheme. toLowerCase() applies
// the full mapping, which differs only for U+0130 (full: i + U+0307).
function simpleLower(ch) {
  return ch === 'İ' ? 'i' : ch.toLowerCase();
}

function charName(ch) {
  if (!isOneGrapheme(ch) || /^\s$/u.test(ch)) return null;
  if (ch === '+') return 'plus';
  return simpleLower(ch);
}

/** The US-QWERTY name of the physical key, or null when it has none. */
export function physicalName(code) {
  return PHYSICAL.get(code) ?? null;
}

/**
 * Whether AltGr is held. AltGr is neither ctrl nor alt (spec 09 §4.4 item 2).
 * @param {KeyboardEvent|WheelEvent|PointerEvent} event
 */
export function altGraphOf(event) {
  return typeof event.getModifierState === 'function' && event.getModifierState('AltGraph');
}

/** The `desen::Modifiers` of an event. */
export function modifiersOf(event) {
  const altGraph = altGraphOf(event);
  return {
    shift: event.shiftKey,
    alt: event.altKey && !altGraph,
    ctrl: event.ctrlKey && !altGraph,
    cmd: event.metaKey,
  };
}

/**
 * The spec key name of a press, or null for keys the shell never sends
 * (CapsLock, media keys, dead keys, IME processing, F13 and above).
 *
 * A character key is named by what it types without modifiers in the active
 * layout: `key` itself when no shift, alt or AltGr is held; otherwise
 * `layoutMap` (navigator.keyboard.getLayoutMap(), Chromium only) gives it,
 * and without one a shifted letter is lowercased and any other modified
 * character falls back to its US-QWERTY name.
 */
export function keyName({ key, code, shift, alt, altGraph }, layoutMap) {
  const named = NAMED.get(key);
  if (named) return named;
  if (typeof key !== 'string' || !isOneGrapheme(key)) return null;
  if (!shift && !alt && !altGraph) return charName(key);
  const unmodified = layoutMap?.get?.(code);
  if (unmodified) return charName(unmodified);
  const hasCase = key.toLowerCase() !== key.toUpperCase();
  if (hasCase && !alt && !altGraph) return charName(key);
  const physical = physicalName(code);
  if (physical && isOneGrapheme(physical) && !NAMED.has(physical)) return physical;
  return charName(key);
}

/**
 * The text a press inserts (spec 09 §6.3), or null. `modifiers` are the
 * reported ones, so AltGr presses keep their text.
 */
export function keyText({ key, name, modifiers, os }) {
  if (name === 'Space') return modifiers.ctrl || modifiers.cmd ? null : ' ';
  if (NAMED.has(key) || !isOneGrapheme(key)) return null;
  if (modifiers.ctrl || modifiers.cmd) return null;
  if (modifiers.alt && os !== 'macos') return null;
  return key;
}
