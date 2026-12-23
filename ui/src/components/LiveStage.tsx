import { useEffect, useState } from 'react';
import { Button, Space, Typography } from 'antd';
import Stage from '../display/Stage';
import StageControls from './StageControls';
import { windowFullscreen, type StageAssets } from '../api/shell';
import type { DisplayState, Round, Winner } from '../api/round';

interface Props {
  state: DisplayState;
  reveal: Winner[] | null;
  spinMs: number;
  assets: StageAssets | null;
  /** 正在开奖中的轮次；没有时只展示结果。 */
  round?: Round;
  busy: boolean;
  onDraw: (r: Round) => void;
  onFinish: (r: Round) => void;
  onDone: () => void;
  onExit: () => void;
}

/** 单屏现场模式：主窗口切无标题栏全屏，只留舞台与底部操作条。与大屏共用 Stage（红线 U3）。 */
export default function LiveStage({ state, reveal, spinMs, assets, round, busy, onDraw, onFinish, onDone, onExit }: Props) {
  const [muted, setMuted] = useState(false);
  useEffect(() => {
    void windowFullscreen(true).catch(() => undefined);
    const key = (e: KeyboardEvent) => { if (e.key === 'Escape') onExit(); };
    window.addEventListener('keydown', key);
    return () => {
      window.removeEventListener('keydown', key);
      void windowFullscreen(false).catch(() => undefined);
    };
    // 仅在进入/离开现场模式时切换窗口
  }, []);

  return (
    <div style={{ position: 'fixed', inset: 0, zIndex: 1500, display: 'flex', flexDirection: 'column', background: '#000' }}>
      <div style={{ flex: 1, minHeight: 0 }}>
        <Stage fill state={state} reveal={reveal} spinMs={spinMs} assets={assets} sound muted={muted} onDone={onDone} />
      </div>
      <Space style={{ justifyContent: 'center', padding: 10 }}>
        {round && (
          <>
            <Button type="primary" size="large" disabled={busy || round.remainingQty <= 0 || reveal !== null} onClick={() => onDraw(round)}>
              抽取一批（{Math.min(round.batchSize, round.remainingQty)} 人）
            </Button>
            <Button size="large" disabled={busy || reveal !== null} onClick={() => onFinish(round)}>收束本轮</Button>
          </>
        )}
        <Button size="large" onClick={onExit}>退出现场模式（Esc）</Button>
        {!round && <Typography.Text style={{ color: '#bbb' }}>当前没有开奖中的轮次</Typography.Text>}
      </Space>
      <StageControls muted={muted} onMute={() => setMuted((m) => !m)} />
    </div>
  );
}
