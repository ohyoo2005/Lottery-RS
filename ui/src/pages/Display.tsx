import { useCallback, useEffect, useState } from 'react';
import { emit, listen } from '@tauri-apps/api/event';
import Stage from '../display/Stage';
import { useControls } from '../display/useControls';
import StageControls from '../components/StageControls';
import { stageAssetsGet, toggleFullscreen, windowFullscreen, type StageAssets } from '../api/shell';
import type { DisplayState, HonorGroup, Winner } from '../api/round';

/**
 * 大屏/预览窗口页（#/display、#/preview）。本窗口不持有令牌（令牌只在管理端内存里），
 * 数据由管理端经 `display://cfg` 推送，开奖表演由 `draw://winners` 触发。与管理端内嵌预览共用 Stage（红线 U3）。
 */
export default function Display() {
  const [state, setState] = useState<DisplayState | null>(null);
  const [reveal, setReveal] = useState<Winner[] | null>(null);
  const [assets, setAssets] = useState<StageAssets | null>(null);
  const [muted, setMuted] = useState(false);
  const [board, setBoard] = useState<HonorGroup[] | null>(null);
  const controls = useControls();
  const isPreview = window.location.hash.startsWith('#/preview');

  const loadAssets = useCallback(() => { stageAssetsGet().then(setAssets).catch(() => undefined); }, []);

  useEffect(() => {
    loadAssets();
    const offs: Promise<() => void>[] = [
      listen<DisplayState>('display://cfg', (e) => setState(e.payload)),
      listen('display://assets', loadAssets),
      listen<HonorGroup[] | null>('display://board', (e) => setBoard(e.payload)),
      listen<{ winners: Winner[] }>('draw://winners', (e) => setReveal(e.payload.winners)),
    ];
    void emit('display://ready', {});
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') void windowFullscreen(false).catch(() => undefined);
      if (e.key === 'F11') { e.preventDefault(); void toggleFullscreen().catch(() => undefined); }
    };
    window.addEventListener('keydown', key);
    return () => {
      offs.forEach((p) => void p.then((f) => f()));
      window.removeEventListener('keydown', key);
    };
  }, [loadAssets]);

  if (!state) return <div style={{ color: '#fff', background: '#222', height: '100vh', padding: 40, boxSizing: 'border-box' }}>等待管理端推送数据…</div>;
  return (
    <div style={{ position: 'fixed', inset: 0, background: '#000', cursor: controls ? 'auto' : 'none' }}>
      <Stage fill state={state} reveal={reveal} assets={assets} sound={!isPreview} muted={muted} board={board}
        spinMs={Math.max(1, assets?.spinSecs ?? 4) * 1000} onDone={() => setReveal(null)} />
      <StageControls visible={controls} muted={muted} onMute={() => setMuted((m) => !m)} />
    </div>
  );
}
