import { useEffect, useState } from 'react';

/** 抽人时的滚动：只滚动真实候选人姓名，保持匀速，结束时直接锁定中奖人（不在旁人姓名上减速）。 */
export function NameSpin({ mode, names, count, accent, stepMs, onTick }: { mode: number; names: string[]; count: number; accent: string; stepMs: number; onTick: () => void }) {
  const [tick, setTick] = useState(0);
  useEffect(() => {
    const id = window.setInterval(() => {
      setTick((n) => n + 1);
      onTick();
    }, stepMs);
    return () => window.clearInterval(id);
  }, [stepMs, onTick]);
  const list = names.length > 0 ? names : ['抽取中'];
  const at = (i: number) => list[i % list.length];
  if (mode === 2) {
    return (
      <div data-testid="name-spin" style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 150px)', gap: 8 }}>
        {Array.from({ length: 9 }, (_, i) => (
          <div key={i} style={{ height: 90, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 28, borderRadius: 8, background: (tick * 4) % 9 === i ? accent : 'rgba(255,255,255,0.15)', color: (tick * 4) % 9 === i ? '#000' : 'inherit' }}>
            {at(i + tick)}
          </div>
        ))}
      </div>
    );
  }
  return (
    <div data-testid="name-spin" style={{ textAlign: 'center' }}>
      <div style={{ fontSize: 72, fontWeight: 800, color: accent, minWidth: 360, ...(mode === 3 ? { border: `3px solid ${accent}`, borderRadius: 12, padding: '12px 32px' } : {}) }}>{at(tick * 7)}</div>
      {count > 1 && <div style={{ fontSize: 24, marginTop: 8 }}>本批 {count} 人</div>}
    </div>
  );
}

/** 抽奖品九宫格：中间为福字，四周八格放奖项，亮灯逐渐放慢后停在结果格。 */
export function PrizeGrid({ cells, target, durationMs, accent, onTick }: { cells: string[]; target: number; durationMs: number; accent: string; onTick: () => void }) {
  const [at, setAt] = useState(0);
  useEffect(() => {
    // 共走 3 圈再到目标；相邻两步的间隔按步序递增，看起来像逐渐停稳
    const steps = 24 + target;
    const weights = Array.from({ length: steps }, (_, i) => 1 + 6 * (i / steps) ** 3);
    const unit = durationMs / weights.reduce((a, b) => a + b, 0);
    let i = 0;
    let id = 0;
    const next = () => {
      id = window.setTimeout(() => {
        i += 1;
        setAt(i % 8);
        onTick();
        if (i < steps) next();
      }, (weights[i] ?? 1) * unit);
    };
    next();
    return () => window.clearTimeout(id);
  }, [target, durationMs, onTick]);
  // 外圈顺时针对应的九宫格位置
  const order = [0, 1, 2, 5, 8, 7, 6, 3];
  return (
    <div data-testid="prize-grid" style={{ display: 'grid', gridTemplateColumns: 'repeat(3, 150px)', gap: 8 }}>
      {Array.from({ length: 9 }, (_, pos) => {
        const i = order.indexOf(pos);
        const on = i === at;
        return (
          <div key={pos} data-on={on} style={{ height: 90, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: i < 0 ? 40 : 24, fontWeight: 700, borderRadius: 8, textAlign: 'center', background: on ? accent : 'rgba(255,255,255,0.15)', color: on ? '#000' : 'inherit' }}>
            {i < 0 ? '福' : cells[i]}
          </div>
        );
      })}
    </div>
  );
}

/** 抽奖品老虎机：三个转轮依次停下并轻微回弹，三格结果一致。 */
export function PrizeReels({ labels, result, durationMs, accent, onTick }: { labels: string[]; result: string; durationMs: number; accent: string; onTick: () => void }) {
  const [tick, setTick] = useState(0);
  const [stopped, setStopped] = useState(0);
  useEffect(() => {
    const step = window.setInterval(() => {
      setTick((n) => n + 1);
      onTick();
    }, 90);
    const stops = [0.6, 0.8, 1].map((k, i) => window.setTimeout(() => setStopped(i + 1), durationMs * k));
    const end = window.setTimeout(() => window.clearInterval(step), durationMs);
    return () => {
      window.clearInterval(step);
      window.clearTimeout(end);
      stops.forEach((s) => window.clearTimeout(s));
    };
  }, [durationMs, onTick]);
  return (
    <div data-testid="prize-reels" style={{ display: 'flex', gap: 12 }}>
      <style>{`@keyframes reel-bounce{0%{transform:translateY(-14px)}55%{transform:translateY(7px)}100%{transform:translateY(0)}}`}</style>
      {[0, 1, 2].map((col) => (
        <div key={col} style={{ width: 170, height: 120, border: `3px solid ${accent}`, borderRadius: 8, display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 30, fontWeight: 800, color: accent, overflow: 'hidden' }}>
          <span style={col < stopped ? { animation: 'reel-bounce 0.35s ease-out' } : undefined}>{col < stopped ? result : labels[(tick + col) % labels.length]}</span>
        </div>
      ))}
    </div>
  );
}
