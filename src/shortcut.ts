type KeyEvent = {
  key: string;
  code: string;
  keyCode: number;
  ctrlKey: boolean;
  altKey: boolean;
  shiftKey: boolean;
  metaKey: boolean;
};

const supported = /^(Key[A-Z]|Digit[0-9]|Numpad[0-9]|Arrow(Up|Down|Left|Right)|F([1-9]|1[0-9]|2[0-4])|Space|Home|End|PageUp|PageDown|Insert|Delete)$/;
const legacyKeys: Record<number, string> = {
  32: 'Space', 33: 'PageUp', 34: 'PageDown', 35: 'End', 36: 'Home',
  37: 'ArrowLeft', 38: 'ArrowUp', 39: 'ArrowRight', 40: 'ArrowDown',
  45: 'Insert', 46: 'Delete',
};

// WebView2 / injected input can omit code even when key and keyCode are valid.
export function keyCodeOf(event: Pick<KeyEvent, 'key' | 'code' | 'keyCode'>): string | null {
  if (supported.test(event.code)) return event.code;
  if (supported.test(event.key)) return event.key;
  if (/^[a-z]$/i.test(event.key)) return `Key${event.key.toUpperCase()}`;
  if (/^[0-9]$/.test(event.key)) return `Digit${event.key}`;
  if (event.key === ' ' || event.key === 'Spacebar') return 'Space';
  if (legacyKeys[event.keyCode]) return legacyKeys[event.keyCode];
  if (event.keyCode >= 65 && event.keyCode <= 90) return `Key${String.fromCharCode(event.keyCode)}`;
  if (event.keyCode >= 48 && event.keyCode <= 57) return `Digit${event.keyCode - 48}`;
  if (event.keyCode >= 96 && event.keyCode <= 105) return `Numpad${event.keyCode - 96}`;
  if (event.keyCode >= 112 && event.keyCode <= 135) return `F${event.keyCode - 111}`;
  return null;
}

export function shortcutOf(event: KeyEvent): string | null {
  if (/^(Control|Alt|Shift|Meta|OS|AltGraph)$/.test(event.key)
    || /^(Control|Alt|Shift|Meta)(Left|Right)$/.test(event.code)
    || [16, 17, 18, 91, 92].includes(event.keyCode)) return null;
  const key = keyCodeOf(event);
  if (!key) throw new Error('Phím này chưa được hỗ trợ. Hãy chọn chữ, số, phím mũi tên hoặc F1–F24.');
  if (!(event.ctrlKey || event.altKey || event.shiftKey || event.metaKey)) {
    throw new Error('Giữ Ctrl, Alt, Shift hoặc Win rồi nhấn thêm một phím. Ví dụ Ctrl + Alt + ↑.');
  }
  return [...(event.ctrlKey ? ['Ctrl'] : []), ...(event.altKey ? ['Alt'] : []),
    ...(event.shiftKey ? ['Shift'] : []), ...(event.metaKey ? ['Super'] : []), key].join('+');
}
