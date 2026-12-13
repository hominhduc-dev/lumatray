import React, { useEffect, useRef, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { Sun, Moon, Monitor as MonitorIcon, Keyboard, RefreshCw, Plus, Trash2, Check, AlertCircle, X, Settings2, Power } from 'lucide-react';
import './style.css';
import { shortcutOf } from './shortcut';

type Monitor = { id: string; name: string; display: string; brightness: number | null; supported: boolean; error: string | null; method: string; cached: boolean };
type Binding = { id: string; shortcut: string; action: 'increase' | 'decrease' | 'set'; target: string; amount: number };
type Settings = { bindings: Binding[] };
const native = isTauri();
const failure = (error: unknown) => typeof error === 'string' ? error : String(error);

function BrightnessSun({ value }: { value: number }) {
  const level = Math.max(0, Math.min(100, value));
  return <svg className="osd-sun" width="58" height="58" viewBox="0 0 64 64" aria-hidden="true">
    <circle cx="32" cy="32" style={{ r: `${8 + level * .035}px` }} fill="currentColor"/>
    {Array.from({ length: 8 }, (_, index) => <line key={index} x1="50" y1="32" x2="62" y2="32" transform={`rotate(${index * 45} 32 32)`} stroke="currentColor" strokeWidth="3.8" strokeLinecap="round" style={{ strokeDasharray: `${Math.max(.01, level * .12)} 20` }}/>) }
  </svg>;
}

function Osd() {
  const [systemLight, setSystemLight] = useState(false);
  const [value, setValue] = useState(0);
  const [shown, setShown] = useState(false);
  const [message, setMessage] = useState('');
  const [label, setLabel] = useState('Độ sáng màn hình');
  const timer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const hideTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const visible = useRef(false);
  const latest = useRef<{ brightness: number | null; label: string }>({ brightness: 0, label: 'Độ sáng màn hình' });
  useEffect(() => {
    const subscriptions = [
      listen<boolean>('system-light-changed', event => setSystemLight(event.payload)),
      listen<string>('operation-error', event => setMessage(event.payload)),
      listen<{ brightness: number | null; label: string }>('hotkey-applied', event => {
        latest.current = event.payload;
        clearTimeout(timer.current);
        clearTimeout(hideTimer.current);
        const reveal = () => {
          setLabel(latest.current.label);
          setValue(latest.current.brightness ?? 0);
          setShown(true);
          timer.current = setTimeout(() => {
            setShown(false);
            hideTimer.current = setTimeout(() => {
              visible.current = false;
              void invoke('osd_visible', { visible: false });
              setMessage('');
            }, 180);
          }, 1500);
        };
        if (visible.current) { reveal(); }
        else {
          visible.current = true;
          void invoke<boolean>('system_light').then(setSystemLight).then(() => invoke('osd_visible', { visible: true })).then(() => {
            requestAnimationFrame(() => requestAnimationFrame(reveal));
          });
        }
      }),
    ];
    return () => {
      subscriptions.forEach(p => { void p.then(off => off()); });
      clearTimeout(timer.current); clearTimeout(hideTimer.current);
    };
  }, []);
  return <div className={`osd-shell ${systemLight ? 'system-light' : ''} ${shown ? 'shown' : ''}`}>
    <div className="osd-indicator" title={message || `${label}: ${value}%`}>
      <BrightnessSun value={value}/>
      <div className="osd-slider-area">
        <div className="osd-track" role="progressbar" aria-label={label} aria-valuemin={0} aria-valuemax={100} aria-valuenow={value}>
          <div className="osd-fill" style={{ width: `${value}%` }}/>
          <span className="osd-thumb" style={{ left: `${value}%` }}/>
        </div>
      </div>
    </div>
  </div>;
}

function App() {
  const [tab, setTab] = useState<'displays' | 'hotkeys' | 'settings'>('displays');
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [changingStartup, setChangingStartup] = useState(false);
  const [changingTheme, setChangingTheme] = useState(false);
  const [notices, setNotices] = useState('');
  const [monitors, setMonitors] = useState<Monitor[]>([]);
  const [settings, setSettings] = useState<Settings>({ bindings: [] });
  const [draft, setDraft] = useState<Record<string, number>>({});
  const [loading, setLoading] = useState(true);
  const [working, setWorking] = useState(false);
  const [saving, setSaving] = useState(false);
  const [dirty, setDirty] = useState(false);
  const [notice, setNotice] = useState<{ text: string; error: boolean } | null>(null);
  const pending = useRef(new Map<string, number>());
  const pumping = useRef(false);
  const debounce = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const mounted = useRef(true);
  const ready = monitors.filter(m => m.supported);

  function report(error: unknown) { setNotice({ text: failure(error), error: true }); }
  async function refresh() {
    if (!native) return;
    setLoading(true);
    try { setMonitors(await invoke<Monitor[]>('list_monitors', { refresh: true })); } catch (error) { report(error); }
    finally { setLoading(false); }
  }
  useEffect(() => {
    mounted.current = true;
    if (!native) { setLoading(false); return; }
    const subscriptions = [
      listen<Monitor[]>('monitors-changed', event => setMonitors(event.payload)),
      listen<string>('operation-error', event => report(event.payload)),
      listen<'displays' | 'hotkeys' | 'settings'>('navigate', event => setTab(event.payload)),
    ];
    void invoke<boolean>('get_autostart').then(setAutostart).catch(report);
    void (async () => {
      try {
        const [screens, config, startup] = await Promise.all([
          invoke<Monitor[]>('list_monitors', { refresh: false }),
          invoke<Settings>('get_settings'),
          invoke<string>('startup_notice'),
        ]);
        if (!mounted.current) return;
        setMonitors(screens);
        setSettings({ bindings: config.bindings.map(binding => ({ ...binding, target: screens.find(screen => screen.id.toLowerCase() === binding.target.toLowerCase() || screen.id.replace(/::0$/, '').toLowerCase() === binding.target.toLowerCase())?.id ?? binding.target })) });
        if (startup.trim()) report(startup);
      } catch (error) { report(error); }
      finally { setLoading(false); }
    })();
    return () => { mounted.current = false; clearTimeout(debounce.current); subscriptions.forEach(p => { void p.then(off => off()); }); };
  }, []);

  async function pump() {
    if (pumping.current || !native) return;
    pumping.current = true; setWorking(true);
    try {
      while (pending.current.size) {
        const [target, value] = pending.current.entries().next().value!;
        pending.current.delete(target);
        try { setMonitors(await invoke<Monitor[]>('set_brightness', { target, value })); }
        catch (error) { report(error); }
        if (!pending.current.has(target)) setDraft(current => { const next = { ...current }; delete next[target]; return next; });
      }
    } finally { pumping.current = false; setWorking(false); }
  }
  function schedule(target: string, value: number) {
    setWorking(true);
    setDraft(current => ({ ...current, [target]: value }));
    pending.current.set(target, value);
    clearTimeout(debounce.current);
    debounce.current = setTimeout(() => { void pump(); }, 140);
  }
  async function preset(value: number) {
    if (!native || working) return;
    setWorking(true);
    try { setMonitors(await invoke<Monitor[]>('set_brightness', { target: 'all', value })); }
    catch (error) { report(error); }
    finally { setWorking(false); }
  }
  function update(id: string, patch: Partial<Binding>) {
    setSettings(current => ({ bindings: current.bindings.map(b => b.id === id ? { ...b, ...patch } : b) })); setDirty(true);
  }
  function addBinding() {
    setSettings(current => ({ bindings: [...current.bindings, { id: crypto.randomUUID(), shortcut: '', action: 'increase', target: 'all', amount: 5 }] })); setDirty(true);
  }
  async function save() {
    setSaving(true); setNotice(null);
    try {
      await invoke('save_settings', { settings });
      setDirty(false); setNotice({ text: 'Đã lưu và kích hoạt các phím tắt.', error: false });
    } catch (error) { report(error); }
    finally { setSaving(false); }
  }
  function capture(event: React.KeyboardEvent<HTMLInputElement>, id: string) {
    if (event.key === 'Tab') return;
    event.preventDefault();
    try {
      const shortcut = shortcutOf(event);
      if (!shortcut) return;
      update(id, { shortcut });
      setNotice(null);
    } catch (error) { report(error instanceof Error ? error.message : error); }
  }
  async function toggleStartup(enabled: boolean) {
    setChangingStartup(true);
    try { setAutostart(await invoke<boolean>('set_autostart', { enabled })); }
    catch (error) { report(error); }
    finally { setChangingStartup(false); }
  }
  async function applyWindowsTheme(light: boolean) {
    setChangingTheme(true);
    setNotice(null);
    try {
      await invoke('set_windows_theme', { light });
      setNotice({ text: light ? 'Đã áp dụng giao diện sáng cho Windows.' : 'Đã áp dụng giao diện tối cho Windows.', error: false });
    } catch (error) { report(error); }
    finally { setChangingTheme(false); }
  }
  const pretty = (shortcut: string) => shortcut.replace(/ArrowUp/g, '↑').replace(/ArrowDown/g, '↓').replace(/ArrowLeft/g, '←').replace(/ArrowRight/g, '→').replace(/Key|Digit/g, '').replace(/Super/g, 'Win').split('+').join(' + ');

  return <div className="app-shell">
    <header className="app-header">
      <div className="brand"><span className="brand-symbol"><Sun size={19}/></span><h1>Luma<span>Tray</span></h1></div>
      <div className="header-actions">
        {tab === 'displays' && <div className="theme-actions" role="group" aria-label="Giao diện Windows" aria-busy={changingTheme}>
          <button className="icon-button" title="Giao diện sáng Windows" aria-label="Giao diện sáng Windows" disabled={!native || changingTheme} onClick={() => void applyWindowsTheme(true)}><Sun size={16} aria-hidden="true"/></button>
          <button className="icon-button" title="Giao diện tối Windows" aria-label="Giao diện tối Windows" disabled={!native || changingTheme} onClick={() => void applyWindowsTheme(false)}><Moon size={16} aria-hidden="true"/></button>
        </div>}
        <button className="icon-button" title="Quét lại màn hình" aria-label="Quét lại màn hình" onClick={() => void refresh()} disabled={!native || loading || working}><RefreshCw size={16} className={loading ? 'spin' : ''}/></button>
      </div>
    </header>
    <nav className="tabs" aria-label="Điều hướng">
      <button className={tab === 'displays' ? 'active' : ''} onClick={() => setTab('displays')}><MonitorIcon size={15}/>Màn hình <span className="count">{monitors.length}</span></button>
      <button className={tab === 'hotkeys' ? 'active' : ''} onClick={() => setTab('hotkeys')}><Keyboard size={15}/>Phím tắt {dirty && <span className="dirty-dot"/>}</button>
      <button className={tab === 'settings' ? 'active' : ''} onClick={() => setTab('settings')}><Settings2 size={15}/>Cài đặt</button>
    </nav>
    <main className="content">
      {!native && <div className="notice"><AlertCircle size={15}/><span>Chế độ xem trước. Mở desktop app để điều khiển màn hình.</span></div>}
      {notice && <div role="alert" className={`notice ${notice.error ? 'error' : 'success'}`}>{notice.error ? <AlertCircle size={15}/> : <Check size={15}/>}<span>{notice.text}</span><button className="icon-button" aria-label="Đóng thông báo" onClick={() => setNotice(null)}><X size={14}/></button></div>}
      {tab === 'displays' ? <>
        <div className="section-heading"><h2>Độ sáng màn hình</h2><span>{working ? 'Đang điều chỉnh…' : `${ready.length}/${monitors.length} sẵn sàng`}</span></div>
        <div className="monitor-list">{monitors.map((monitor, index) => <section className={`monitor-card ${!monitor.supported ? 'unavailable' : ''}`} key={monitor.id}>
          <div className="monitor-heading"><span className="display-number">{index + 1}</span><div className="monitor-name"><h3 title={monitor.name}>{monitor.name}</h3><p>{monitor.display.replace('\\\\.\\', '')} <span className="device-status">· {monitor.method === 'wmi' ? 'WMI' : 'DDC/CI'}{!monitor.supported ? ' · chưa sẵn sàng' : monitor.cached ? ' · giá trị đã lưu' : ''}</span></p></div><strong className="brightness-value">{monitor.supported ? (draft[monitor.id] ?? monitor.brightness ?? '—') : '—'}<small>%</small></strong></div>
          <div className="slider-row"><Moon size={14}/><input aria-label={`Độ sáng màn hình ${index + 1} ${monitor.name}`} type="range" min="0" max="100" disabled={!native || !monitor.supported || loading} value={draft[monitor.id] ?? monitor.brightness ?? 0} style={{ '--value': `${draft[monitor.id] ?? monitor.brightness ?? 0}%` } as React.CSSProperties} onChange={event => schedule(monitor.id, Number(event.target.value))}/><Sun size={17}/></div>
          {monitor.error && <p className="device-error">{monitor.error}</p>}
        </section>)}</div>
        {!monitors.length && <div className="empty"><MonitorIcon size={27}/><h3>{loading ? 'Đang tìm màn hình…' : 'Chưa có màn hình'}</h3><p>Bật DDC/CI trong menu màn hình rồi bấm quét lại.</p></div>}
        <section className="presets"><div className="section-heading"><h2>Đặt nhanh</h2><span>Tất cả màn hình</span></div><div className="preset-actions"><button disabled={!native || !ready.length || working || loading} onClick={() => void preset(25)}><Moon size={15}/><span>Ban đêm</span><strong>25%</strong></button><button disabled={!native || !ready.length || working || loading} onClick={() => void preset(60)}><Sun size={16}/><span>Làm việc</span><strong>60%</strong></button><button disabled={!native || !ready.length || working || loading} onClick={() => void preset(100)}><Sun size={17}/><span>Tối đa</span><strong>100%</strong></button></div></section>
      </> : tab === 'hotkeys' ? <>
        <div className="section-heading"><h2>Phím tắt toàn hệ thống</h2><button className="text-button" onClick={addBinding} disabled={settings.bindings.length >= 30 || saving}><Plus size={14}/>Thêm</button></div>
        <div className="bindings">{settings.bindings.map((binding, index) => <section className="binding-card" key={binding.id}>
          <div className="binding-heading"><span className="binding-number">{index + 1}</span><h3>{binding.action === 'increase' ? 'Tăng độ sáng' : binding.action === 'decrease' ? 'Giảm độ sáng' : 'Đặt độ sáng'}</h3><button className="icon-button" aria-label={`Xóa hotkey ${index + 1}`} disabled={saving} onClick={() => { setSettings(current => ({ bindings: current.bindings.filter(b => b.id !== binding.id) })); setDirty(true); }}><Trash2 size={14}/></button></div>
          <div className="binding-fields">
            <label>Tổ hợp phím<input className="shortcut-input" aria-label={`Tổ hợp phím ${index + 1}`} readOnly onFocus={() => { if (native) void invoke('pause_hotkeys', { paused: true }).catch(report); }} onBlur={() => { if (native) void invoke('pause_hotkeys', { paused: false }).catch(report); }} placeholder="Bấm rồi nhấn tổ hợp…" value={pretty(binding.shortcut)} onKeyDown={event => capture(event, binding.id)} disabled={saving}/></label>
            <label>Hành động<select value={binding.action} disabled={saving} onChange={event => update(binding.id, { action: event.target.value as Binding['action'] })}><option value="increase">Tăng độ sáng</option><option value="decrease">Giảm độ sáng</option><option value="set">Đặt độ sáng</option></select></label>
            <label>Màn hình<select value={binding.target} disabled={saving} onChange={event => update(binding.id, { target: event.target.value })}><option value="all">Tất cả màn hình</option><option value="cursor">Màn hình có con trỏ</option>{monitors.map((monitor, i) => <option key={monitor.id} value={monitor.id}>{i + 1}. {monitor.name}</option>)}{!['all', 'cursor', ...monitors.map(m => m.id)].includes(binding.target) && <option value={binding.target}>Đã ngắt kết nối</option>}</select></label>
            <label>{binding.action === 'set' ? 'Độ sáng (%)' : 'Bước (%)'}<input aria-label={`Mức điều chỉnh ${index + 1}`} type="number" min={binding.action === 'set' ? 0 : 1} max="100" value={binding.amount} disabled={saving} onChange={event => update(binding.id, { amount: Number(event.target.value) })}/></label>
          </div>
        </section>)}</div>
        {!settings.bindings.length && <div className="empty"><Keyboard size={27}/><h3>Thêm phím tắt của bạn</h3><p>Tăng, giảm hoặc đặt nhanh mức sáng bằng tổ hợp phím.</p><button className="button secondary" onClick={addBinding}><Plus size={14}/>Thêm phím tắt</button></div>}
        <p className="hint">Giữ Ctrl, Alt, Shift hoặc Win và nhấn thêm một phím trong ô tổ hợp.</p>
      </> : <section className="settings-panel">
        <div className="section-heading"><h2>Khởi động & chạy nền</h2></div>
        <label className="setting-row"><span className="setting-icon"><Power size={18}/></span><span className="setting-copy"><strong>Khởi động cùng Windows</strong><small>Tự chạy ẩn ở khay hệ thống khi đăng nhập.</small></span><input className="toggle" type="checkbox" role="switch" aria-label="Khởi động cùng Windows" checked={autostart ?? false} disabled={!native || autostart === null || changingStartup} onChange={event => void toggleStartup(event.target.checked)}/></label>
        <div className="background-info"><h3>Gọn trong system tray</h3><p>Khởi động cùng Windows sẽ không bật cửa sổ giao diện. Hotkey và preset vẫn hoạt động.</p><p>Nhấn icon tray để mở app; chuột phải để chọn Ban đêm, Làm việc, Tối đa hoặc Thoát.</p></div>
        <button className="button secondary preview-osd" disabled={!native} onClick={() => void invoke('preview_osd').catch(report)}><Sun size={15}/>Xem thử hiệu ứng độ sáng</button>
        <p className="hint">Mở app thủ công vẫn hiện cửa sổ. Tùy chọn được áp dụng ngay.</p>
        <details className="licenses" onToggle={event => { if (event.currentTarget.open && !notices && native) void invoke<string>('third_party_notices').then(setNotices).catch(report); }}><summary>Giấy phép nguồn mở</summary><pre>{notices || 'Đang tải…'}</pre></details>
      </section>}
    </main>
    <footer className="app-footer">{tab === 'hotkeys' ? <><span>{dirty ? 'Có thay đổi chưa lưu' : `${settings.bindings.length} phím tắt đã lưu`}</span><button className="button primary" onClick={() => void save()} disabled={!native || saving || !dirty}><Check size={14}/>{saving ? 'Đang lưu…' : 'Lưu phím tắt'}</button></> : <><span className="tray-hint"><span className="status-dot"/>Đóng cửa sổ để chạy nền</span><button className="text-button" onClick={() => setTab('hotkeys')}><Keyboard size={14}/>Phím tắt</button></>}</footer>
  </div>;
}

const osdMode = new URLSearchParams(location.search).has('osd');
document.documentElement.classList.toggle('osd-mode', osdMode);
createRoot(document.getElementById('root')!).render(osdMode ? <Osd/> : <App/>);
