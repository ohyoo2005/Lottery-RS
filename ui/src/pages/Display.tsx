import { useEffect, useState } from 'react';
import { emit, listen } from '@tauri-apps/api/event';
import Stage from '../display/Stage';
import type { DisplayState, Winner } from '../api/round';

/**
 * 大屏/预览窗口页（#/display、#/preview）。本窗口不持有令牌（令牌只在管理端内存里），
 * 数据由管理端经 `display://cfg` 推送，开奖表演由 `draw://winners` 触发。与管理端内嵌预览共用 Stage（红线 U3）。
 */
export default function Display() {
  const [state, setState] = useState<DisplayState | null>(null);
  const [reveal, setReveal] = useState<Winner[] | null>(null);

  useEffect(() => {
    const offs: Promise<() => void>[] = [
      listen<DisplayState>('display://cfg', (e) => setState(e.payload)),
      listen<{ winners: Winner[] }>('draw://winners', (e) => setReveal(e.payload.winners)),
    ];
    void emit('display://ready', {});
    return () => {
      offs.forEach((p) => void p.then((f) => f()));
    };
  }, []);

  if (!state) return <div style={{ color: '#fff', background: '#222', minHeight: '100vh', padding: 40 }}>等待管理端推送数据…</div>;
  return (
    <div style={{ minHeight: '100vh', background: '#000', padding: 24 }}>
      <Stage state={state} reveal={reveal} spinMs={3000} onDone={() => setReveal(null)} />
    </div>
  );
}
