import { test } from 'node:test';
import assert from 'node:assert/strict';
import { keyCodeOf, shortcutOf } from '../src/shortcut.ts';
const event = (patch = {}) => ({ key: 'ArrowUp', code: 'ArrowUp', keyCode: 38, ctrlKey: true, altKey: true, shiftKey: false, metaKey: false, ...patch });

test('records standard physical key codes', () => {
  assert.equal(shortcutOf(event()), 'Ctrl+Alt+ArrowUp');
});
test('records arrow shortcut when WebView2 omits code', () => {
  assert.equal(shortcutOf(event({ code: '' })), 'Ctrl+Alt+ArrowUp');
  assert.equal(shortcutOf(event({ code: 'Unidentified' })), 'Ctrl+Alt+ArrowUp');
});
test('falls back to virtual key when both names are unavailable', () => {
  assert.equal(shortcutOf(event({ code: '', key: 'Unidentified' })), 'Ctrl+Alt+ArrowUp');
});
test('normalizes letters, digits, space and function keys', () => {
  assert.equal(keyCodeOf(event({ code: '', key: 'a', keyCode: 65 })), 'KeyA');
  assert.equal(keyCodeOf(event({ code: '', key: '1', keyCode: 49 })), 'Digit1');
  assert.equal(keyCodeOf(event({ code: '', key: ' ', keyCode: 32 })), 'Space');
  assert.equal(keyCodeOf(event({ code: '', key: 'F8', keyCode: 119 })), 'F8');
});
test('modifier-only events do not show an unsupported-key error', () => {
  assert.equal(shortcutOf(event({ code: '', key: 'Control', keyCode: 17 })), null);
  assert.equal(shortcutOf(event({ code: 'AltLeft', key: 'Unidentified', keyCode: 0 })), null);
});
test('rejects plain keys and unsupported keys', () => {
  assert.throws(() => shortcutOf(event({ ctrlKey: false, altKey: false })), /Giữ Ctrl/);
  assert.throws(() => shortcutOf(event({ code: '', key: 'Unidentified', keyCode: 0 })), /chưa được hỗ trợ/);
});
