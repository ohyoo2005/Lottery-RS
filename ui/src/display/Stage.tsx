import { useEffect, useMemo, useRef, useState } from 'react';
import type { DisplayState, Winner } from '../api/round';
import { resolveStyle } from './style';

/** 动画占位字（纯表演，不含任何随机性与真实名单；红线 T1/F2）。 */
const GLYPHS = '赵钱孙李周吴郑王冯陈褚卫蒋沈韩杨朱秦尤许何吕施张孔曹严华金魏陶姜'.split('');
export const MODE_LABEL = ['滚动', '转盘', '九宫格', '老虎机'];

interface Props {
  state: DisplayState;
  /** 本次要“表演”的开奖结果（结果早已在事务里确定）。 */
  reveal: Winner[] | null;
  spinMs: number;
  /** 表演结束回调（用于清空 reveal）。 */
  onDone?: () => void;
  /** 低性能降级：关闭花哨动画（D5）。 */
  simple?: boolean;
}

/**
 * 大屏与预览共用的舞台组件（红线 U3）：两个窗口只是挂载位置不同，渲染逻辑与数据结构完全一致。
 */
/**
 * D5 自动降级（PV-31）：挂载后用 requestAnimationFrame 实测约 1.5 秒帧率，低于 24fps 就切到“简化动画”，
 * 保证低配投影电脑上抽奖流程不卡顿。动画只是表演，降级不影响任何结果。
 */
function useLowFps(): boolean {
  const [low, setLow] = useState(false);
  useEffect(() => {
    if (typeof requestAnimationFrame === 'undefined') return;
    let frames = 0;
    let id = 0;
    const t0 = performance.now();
    const loop = (t: number) => {
      frames += 1;
      if (t - t0 >= 1500) {
        setLow((frames * 1000) / (t - t0) < 24);
        return;
      }
      id = requestAnimationFrame(loop);
    };
    id = requestAnimationFrame(loop);
    return () => cancelAnimationFrame(id);
  }, []);
  return low;
}

export default function Stage({ state, reveal, spinMs, onDone, simple: simpleProp }: Props) {
  const lowFps = useLowFps();
  const simple = simpleProp ?? lowFps;
  const st = useMemo(() => resolveStyle(state.style), [state.style]);
  const [tick, setTick] = useState(0);
  const [phase, setPhase] = useState<'idle' | 'spin'>('idle');
  const [shown, setShown] = useState<Winner[]>([]);
  const doneRef = useRef(onDone);
  doneRef.current = onDone;

  useEffect(() => {
    if (!reveal || reveal.length === 0) return;
    setPhase('spin');
    const step = window.setInterval(() => setTick((n) => n + 1), simple ? 200 : 70);
    const end = window.setTimeout(() => {
      window.clearInterval(step);
      setPhase('idle');
      setShown(reveal);
      doneRef.current?.();
    }, spinMs);
    return () => {
      window.clearInterval(step);
      window.clearTimeout(end);
    };
  }, [reveal, spinMs, simple]);

  // 无表演时，显示最近一批结果（刷新/新开窗口后可恢复）
  const idleWinners = shown.length > 0 ? shown : state.winners.slice(-(state.round?.batchSize ?? 1));
  const round = state.round;

  return (
    <div
      data-testid="stage"
      data-mode={state.drawMode}
      style={{ background: st.background, color: st.textColor, minHeight: 360, padding: 24, borderRadius: 8, display: 'flex', flexDirection: 'column', gap: 16 }}
    >
      <div style={{ textAlign: 'center', fontSize: 28, fontWeight: 700 }}>{st.title || state.activityName}</div>
      {round && (
        <div style={{ textAlign: 'center', fontSize: 18 }}>
          {round.prizeName} · {round.name}（{round.statusLabel}）· 已抽 {round.drawnCount} / 剩余名额 {round.remainingQty}
        </div>
      )}
      {round?.seedHash && st.showSeedHash && (
        <div style={{ textAlign: 'center', fontSize: 12, opacity: 0.8, wordBreak: 'break-all' }}>
          公示：名单池 {round.poolTotal} 人 · seed_hash {round.seedHash}
        </div>
      )}
      <div style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center' }}>
        {phase === 'spin' ? (
          <Spinner mode={state.drawMode} tick={tick} accent={st.accent} count={reveal?.length ?? 1} />
        ) : idleWinners.length > 0 ? (
          <WinnerList winners={idleWinners} accent={st.accent} />
        ) : (
          <div style={{ fontSize: 22, opacity: 0.85 }}>{round ? '准备就绪，等待开奖' : '暂无进行中的轮次'}</div>
        )}
      </div>
    </div>
  );
}

function glyph(i: number): string {
  return GLYPHS[((i % GLYPHS.length) + GLYPHS.length) % GLYPHS.length] ?? '？';
}

function Spinner({ mode, tick, accent, count }: { mode: number; tick: number; accent: string; count: number }) {
  const big = { fontSize: 64, fontWeight: 800, color: accent } as const;
  if (mode === 1) {
    // 转盘：扇区高亮逐格移动
    return (
      <div style={{ position: 'relative', width: 240, height: 240, borderRadius: '50%', border: `6px solid ${accent}`, overflow: 'hidden' }}>
        {Array.from({ length: 8 }, (_, i) => (
          <div
            key={i}
            style={{
              position: 'absolute', inset: 0,
              transform: `rotate(${i * 45}deg)`,
              clipPath: 'polygon(50% 50%, 50% 0, 85% 15%)',
              background: tick % 8 === i ? accent : 'rgba(255,255,255,0.15)',
            }}
          />
        ))}
        <div style={{ position: 'absolute', inset: 0, display: 'flex', alignItems: 'center', justifyContent: 'center', ...big }}>{glyph(tick)}</div>
      </div>
    );
  }
  if (mode === 2) {
    return (
      <div style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 90px)', gap: 8 }}>
        {Array.from({ length: 9 }, (_, i) => (
          <div key={i} style={{ height: 90, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 36, borderRadius: 8, background: tick % 9 === i ? accent : 'rgba(255,255,255,0.15)', color: tick % 9 === i ? '#000' : 'inherit' }}>
            {glyph(i + tick)}
          </div>
        ))}
      </div>
    );
  }
  if (mode === 3) {
    return (
      <div style={{ display: 'flex', gap: 12 }}>
        {[0, 1, 2].map((col) => (
          <div key={col} style={{ width: 90, height: 120, border: `3px solid ${accent}`, borderRadius: 8, display: 'flex', alignItems: 'center', justifyContent: 'center', ...big }}>
            {glyph(tick * (col + 1) + col * 7)}
          </div>
        ))}
      </div>
    );
  }
  return (
    <div style={big}>
      {glyph(tick)}
      {glyph(tick + 5)}
      {glyph(tick + 11)}
      <span style={{ fontSize: 20, marginLeft: 12 }}>×{count}</span>
    </div>
  );
}

function WinnerList({ winners, accent }: { winners: Winner[]; accent: string }) {
  return (
    <div style={{ display: 'flex', flexWrap: 'wrap', gap: 12, justifyContent: 'center' }}>
      {winners.map((w) => (
        <div key={w.id} style={{ border: `2px solid ${accent}`, borderRadius: 10, padding: '10px 18px', textAlign: 'center', minWidth: 140 }}>
          <div style={{ fontSize: 28, fontWeight: 700, color: accent }}>{w.name}</div>
          <div style={{ fontSize: 14, opacity: 0.9 }}>{w.department} · {w.staffNo}</div>
        </div>
      ))}
    </div>
  );
}
