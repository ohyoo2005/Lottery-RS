import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { ROUND, type DisplayState, type HonorGroup, type Winner } from '../api/round';
import { resolveStyle } from './style';
import { stageLayout, winnerSize } from './layout';
import Wheel from './Wheel';
import GameStage from './GameStage';
import HonorBoard from './HonorBoard';
import { NameSpin } from './Spinners';
import { nameSectors } from './motion';
import { StageSound, type SoundConfig } from './sound';
import { assetUrl, type StageAssets } from '../api/shell';

export const MODE_LABEL = ['姓名滚动', '大转盘', '九宫格', '老虎机'];

interface Props {
  state: DisplayState;
  /** 本次要“表演”的开奖结果（结果早已在事务里确定）。 */
  reveal: Winner[] | null;
  spinMs: number;
  /** 表演结束回调（用于清空 reveal）。 */
  onDone?: () => void;
  /** 低性能降级：关闭花哨动画（D5）。 */
  simple?: boolean;
  /** 铺满父容器（大屏/现场模式）；否则按宽度缩放的内嵌预览。 */
  fill?: boolean;
  /** 背景图、音效与显示开关。 */
  assets?: StageAssets | null;
  /** 是否在本舞台出声（内嵌预览不出声）。 */
  sound?: boolean;
  muted?: boolean;
  /** 非空时展示全场中奖榜单。 */
  board?: HonorGroup[] | null;
}

export function soundConfig(a: StageAssets | null | undefined, muted: boolean): SoundConfig {
  return {
    enabled: !muted && (a?.sfxEnabled ?? true),
    theme: a?.sfxTheme ?? 'classic',
    volume: a?.volume ?? 60,
    musicEnabled: !muted && (a?.musicEnabled ?? false),
    bgm: assetUrl(a ?? null, 'bgm'),
    spin: assetUrl(a ?? null, 'sfx_spin'),
    win: assetUrl(a ?? null, 'sfx_win'),
  };
}

function useBox(): [(el: HTMLDivElement | null) => void, { w: number; h: number }] {
  const [el, setEl] = useState<HTMLDivElement | null>(null);
  const [box, setBox] = useState({ w: 0, h: 0 });
  useEffect(() => {
    if (!el) return;
    const read = () => setBox({ w: el.clientWidth, h: el.clientHeight });
    read();
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(read);
    ro.observe(el);
    return () => ro.disconnect();
  }, [el]);
  return [setEl, box];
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

export default function Stage({ state, reveal, spinMs, onDone, simple: simpleProp, fill = false, assets, sound = false, muted = false, board = null }: Props) {
  const lowFps = useLowFps();
  const simple = simpleProp ?? lowFps;
  const st = useMemo(() => resolveStyle(state.style), [state.style]);
  const [phase, setPhase] = useState<'idle' | 'spin'>('idle');
  const [shown, setShown] = useState<Winner[]>([]);
  const doneRef = useRef(onDone);
  doneRef.current = onDone;
  const soundRef = useRef<StageSound | null>(null);
  const [ref, box] = useBox();
  const l = stageLayout(box.w, box.h, fill);
  const bgImage = assetUrl(assets ?? null, 'stage_background');

  useEffect(() => {
    if (!sound) return;
    const s = new StageSound(soundConfig(assets, muted));
    soundRef.current = s;
    s.startMusic();
    return () => {
      s.dispose();
      soundRef.current = null;
    };
  }, [sound, assets, muted]);

  // 换轮次、作废后不再展示之前的结果
  const voided = state.round?.status === ROUND.VOIDED;
  useEffect(() => setShown([]), [state.round?.id, voided]);

  const getSound = useCallback(() => soundRef.current, []);
  const onTick = useCallback(() => soundRef.current?.tick(), []);
  const useWheel = state.drawMode === 1;
  const motion = Math.max(600, spinMs - 900);

  useEffect(() => {
    if (!reveal || reveal.length === 0) return;
    setPhase('spin');
    soundRef.current?.startSpin();
    const end = window.setTimeout(() => {
      soundRef.current?.stopSpin();
      soundRef.current?.win();
      setPhase('idle');
      setShown(reveal);
      doneRef.current?.();
    }, spinMs);
    return () => {
      window.clearTimeout(end);
      soundRef.current?.stopSpin();
    };
  }, [reveal, spinMs]);

  const round = state.round;
  const candidates = useMemo(() => state.candidates ?? [], [state.candidates]);
  // 表演开始时固定候选名单，中途刷新数据不改变盘面
  const atStart = useRef(candidates);
  if (phase === 'idle' && !reveal) atStart.current = candidates;

  // 无表演时，显示最近一批结果（刷新/新开窗口后可恢复）
  const idleWinners = voided ? [] : shown.length > 0 ? shown : state.winners.slice(-(round?.batchSize ?? 1));
  // 本轮更早抽出的人：表演中的这一批不提前出现
  const hidden = new Set((phase === 'spin' || reveal ? (reveal ?? []) : idleWinners).map((w) => w.id));
  const earlier = voided ? [] : state.winners.filter((w) => !hidden.has(w.id));

  let body: ReactNode;
  if (board) {
    body = <HonorBoard groups={board} accent={st.accent} showDepartment={assets?.showDepartment ?? true} />;
  } else if (state.game) {
    body = <GameStage key={state.game.id} game={state.game} drawMode={state.drawMode} spinMs={spinMs} simple={simple} accent={st.accent} sound={getSound} />;
  } else if (phase === 'spin') {
    const one = useWheel && reveal?.length === 1 ? reveal[0] : undefined;
    if (one) {
      const w = nameSectors(atStart.current, one.name, one.seq);
      body = <Wheel sectors={w.names.map((label) => ({ label, weight: 1 }))} target={w.index} durationMs={motion} simple={simple} onTick={onTick} />;
    } else {
      body = <NameSpin mode={state.drawMode} names={atStart.current} count={reveal?.length ?? 1} accent={st.accent} stepMs={simple ? 200 : 90} onTick={onTick} />;
    }
  } else if (voided) {
    body = <div style={{ fontSize: 40 }}>本轮结果已作废，将重新抽取</div>;
  } else if (idleWinners.length > 0) {
    body = (
      <FitBox>
        <WinnerList winners={idleWinners} accent={st.accent} showDepartment={assets?.showDepartment ?? true} />
      </FitBox>
    );
  } else if (useWheel && round && round.batchSize === 1 && candidates.length > 1) {
    body = <Wheel sectors={candidates.slice(0, 12).map((label) => ({ label, weight: 1 }))} target={null} durationMs={motion} simple={simple} />;
  } else {
    body = <div style={{ fontSize: 36, opacity: 0.85 }}>{round ? '准备就绪，等待开奖' : '暂无进行中的轮次'}</div>;
  }

  return (
    <div
      ref={ref}
      data-testid="stage"
      data-mode={state.drawMode}
      onClick={() => soundRef.current?.unlock()}
      style={{
        position: 'relative', overflow: 'hidden', width: '100%', height: fill ? '100%' : l.outerH,
        backgroundColor: st.background, color: st.textColor, borderRadius: fill ? 0 : 8,
        backgroundImage: bgImage ? `url("${bgImage}")` : undefined, backgroundSize: 'cover', backgroundPosition: 'center',
      }}
    >
      <div
        style={{
          position: 'absolute', top: 0, left: 0, width: l.innerW, height: l.innerH, transform: `scale(${l.scale})`, transformOrigin: 'top left',
          padding: 32, boxSizing: 'border-box', display: 'flex', flexDirection: 'column', gap: 16,
          textShadow: bgImage ? '0 2px 8px rgba(0,0,0,0.7)' : undefined,
        }}
      >
        <div style={{ textAlign: 'center', fontSize: 48, fontWeight: 700 }}>{st.title || state.activityName}</div>
        {!board && !state.game && round && (assets?.showRoundInfo ?? true) && (
          <div data-testid="round-info" style={{ textAlign: 'center', fontSize: 28 }}>
            {round.prizeName} · {round.name}
            {(assets?.showRemaining ?? true) && ` · 已抽 ${round.drawnCount} / 剩余名额 ${round.remainingQty}`}
          </div>
        )}
        {!board && !state.game && round?.seedHash && st.showSeedHash && (
          <div style={{ textAlign: 'center', fontSize: 16, opacity: 0.85 }}>
            名单池 {round.poolTotal} 人 · 公平公示码 {round.seedHash.slice(0, 8)}
          </div>
        )}
        <div style={{ flex: 1, minHeight: 0, display: 'flex', alignItems: 'center', justifyContent: 'center', overflow: 'hidden' }}>{body}</div>
        {!board && !state.game && earlier.length > 0 && (
          <div data-testid="earlier-winners" style={{ fontSize: 18, textAlign: 'center', opacity: 0.9, maxHeight: 56, overflow: 'hidden' }}>
            本轮已中奖：{earlier.slice(-40).map((w) => w.name).join('、')}{earlier.length > 40 ? ` 等 ${earlier.length} 人` : ''}
          </div>
        )}
      </div>
    </div>
  );
}

/** 内容高过可用区域时整体缩小，保证中奖名单完整可见（姓名长短、人数多少都适用）。 */
function FitBox({ children }: { children: ReactNode }) {
  const outer = useRef<HTMLDivElement>(null);
  const inner = useRef<HTMLDivElement>(null);
  const [k, setK] = useState(1);
  useLayoutEffect(() => {
    const o = outer.current;
    const i = inner.current;
    // offset/client 尺寸不受 transform 影响，不会来回抖动
    if (!o || !i || i.offsetHeight === 0) return;
    const next = Math.min(1, o.clientHeight / i.offsetHeight);
    setK((prev) => (Math.abs(prev - next) > 0.005 ? next : prev));
  });
  return (
    <div ref={outer} style={{ width: '100%', height: '100%', display: 'flex', alignItems: 'center', justifyContent: 'center', overflow: 'hidden' }}>
      <div ref={inner} style={{ width: '100%', flexShrink: 0, transform: `scale(${k})` }}>{children}</div>
    </div>
  );
}

function WinnerList({ winners, accent, showDepartment }: { winners: Winner[]; accent: string; showDepartment: boolean }) {
  const z = winnerSize(winners.length);
  return (
    <div style={{ display: 'flex', flexWrap: 'wrap', gap: winners.length > 40 ? 6 : 16, justifyContent: 'center' }}>
      {winners.map((w) => (
        <div key={w.id} style={{ border: `2px solid ${accent}`, borderRadius: 10, padding: z.pad, textAlign: 'center', minWidth: z.min, background: 'rgba(0,0,0,0.18)' }}>
          <div style={{ fontSize: z.name, fontWeight: 700, color: accent }}>{w.name}</div>
          <div style={{ fontSize: z.sub, opacity: 0.9 }}>{showDepartment && w.department ? `${w.department} · ` : ''}{w.staffNo}</div>
        </div>
      ))}
    </div>
  );
}
