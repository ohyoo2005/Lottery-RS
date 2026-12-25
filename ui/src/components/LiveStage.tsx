import { useEffect, useRef, useState, type ReactNode } from 'react';
import { Button, Space } from 'antd';
import Stage from '../display/Stage';
import { useControls } from '../display/useControls';
import StageControls from './StageControls';
import { windowFullscreen, type StageAssets } from '../api/shell';
import type { DisplayState, HonorGroup, Round, Winner } from '../api/round';

interface Props {
  state: DisplayState;
  reveal: Winner[] | null;
  spinMs: number;
  assets: StageAssets | null;
  /** 正在开奖中的轮次；没有时只展示结果。 */
  round?: Round;
  board?: HonorGroup[] | null;
  /** “抽奖品”进行中时的选人操作区。 */
  gameControls?: ReactNode;
  busy: boolean;
  onDraw: (r: Round) => void;
  onFinish: (r: Round) => void;
  onDone: () => void;
  onExit: () => void;
}

/** 单屏现场模式：舞台铺满全屏，操作条悬浮且自动隐藏。与大屏共用 Stage（红线 U3）。 */
export default function LiveStage({ state, reveal, spinMs, assets, round, board, gameControls, busy, onDraw, onFinish, onDone, onExit }: Props) {
  const [muted, setMuted] = useState(false);
  const idle = useControls();
  const [focused, setFocused] = useState(false);
  // 正在操作条里输入时不自动隐藏
  const visible = idle || focused;
  const canDraw = !!round && !busy && round.remainingQty > 0 && reveal === null;
  const draw = useRef<() => void>(() => undefined);
  draw.current = () => { if (round && canDraw) onDraw(round); };

  useEffect(() => {
    void windowFullscreen(true).catch(() => undefined);
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onExit();
      if (e.target instanceof HTMLInputElement) return;
      if (e.key === ' ' || e.key === 'Enter') {
        e.preventDefault();
        if (e.type === 'keydown' && !e.repeat) draw.current();
      }
    };
    window.addEventListener('keydown', key);
    window.addEventListener('keyup', key);
    return () => {
      window.removeEventListener('keydown', key);
      window.removeEventListener('keyup', key);
      void windowFullscreen(false).catch(() => undefined);
    };
    // 仅在进入/离开现场模式时切换窗口
  }, []);

  return (
    <div style={{ position: 'fixed', inset: 0, zIndex: 1500, background: '#000', cursor: visible ? 'auto' : 'none' }}>
      <Stage fill state={state} reveal={reveal} spinMs={spinMs} assets={assets} sound muted={muted} onDone={onDone} board={board} />
      <div data-testid="live-controls" onFocus={() => setFocused(true)} onBlur={() => setFocused(false)} style={{ position: 'absolute', left: 0, right: 0, bottom: 14, display: 'flex', justifyContent: 'center', opacity: visible ? 1 : 0, pointerEvents: visible ? 'auto' : 'none', transition: 'opacity 0.3s' }}>
        <Space style={{ background: 'rgba(0,0,0,0.35)', padding: '8px 14px', borderRadius: 999 }}>
          {gameControls}
          {round && (
            <>
              <Button type="primary" disabled={!canDraw} onClick={() => draw.current()}>
                抽取一批（{Math.min(round.batchSize, round.remainingQty)} 人）· 空格
              </Button>
              <Button ghost disabled={busy || reveal !== null} onClick={() => onFinish(round)}>收束本轮</Button>
            </>
          )}
          <Button ghost onClick={onExit}>退出现场模式（Esc）</Button>
        </Space>
      </div>
      <StageControls muted={muted} visible={visible} onMute={() => setMuted((m) => !m)} />
    </div>
  );
}
