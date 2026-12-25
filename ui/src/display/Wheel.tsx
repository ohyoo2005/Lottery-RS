import { useEffect, useRef } from 'react';
import { angleAt, layoutSectors, pegsCrossed, stopAngle, type Arc } from './motion';

/**
 * 传统中式大转盘（自绘 SVG）。纯表演：停在哪一格由传入的 target 决定（红线 F2）。
 * 转动带阻尼：越过一点再回摆；指针拨片经过分界钉时摆动，并触发一次“嗒”声。
 */
export interface WheelSector {
  label: string;
  /** 扇区大小按此比例分配（抽奖品为剩余签数，姓名转盘全部为 1） */
  weight: number;
  blank?: boolean;
}

const BULBS = 24;
const C = 200;

const point = (r: number, deg: number): [number, number] => {
  const a = ((deg - 90) * Math.PI) / 180;
  return [C + r * Math.cos(a), C + r * Math.sin(a)];
};

const sector = (a: Arc, r: number): string => {
  if (a.span >= 359.99) return `M${C},${C - r} A${r},${r} 0 1 1 ${C - 0.01},${C - r} Z`;
  const [x1, y1] = point(r, a.start);
  const [x2, y2] = point(r, a.start + a.span);
  return `M${C},${C} L${x1},${y1} A${r},${r} 0 ${a.span > 180 ? 1 : 0} 1 ${x2},${y2} Z`;
};

interface Props {
  sectors: WheelSector[];
  /** 本次要停到的扇区；null 表示静止 */
  target: number | null;
  durationMs: number;
  simple: boolean;
  onTick?: () => void;
}

export default function Wheel({ sectors, target, durationMs, simple, onTick }: Props) {
  const arcs = layoutSectors(sectors.map((s) => s.weight), 18);
  const rotor = useRef<SVGGElement>(null);
  const flapper = useRef<SVGPathElement>(null);
  const deg = useRef(0);
  const spins = useRef(0);
  const live = useRef({ arcs, onTick });
  live.current = { arcs, onTick };
  const spinning = target !== null;

  useEffect(() => {
    if (target === null) return;
    spins.current += 1;
    const from = deg.current;
    const turns = simple ? 3 : Math.max(5, Math.round(durationMs / 700));
    const to = stopAngle(live.current.arcs, target, from, spins.current, turns);
    let id = 0;
    let lastTick = 0;
    const t0 = performance.now();
    const frame = (t: number) => {
      const next = angleAt((t - t0) / durationMs, from, to);
      const hit = pegsCrossed(live.current.arcs, deg.current, next) > 0;
      deg.current = next;
      if (rotor.current) rotor.current.style.transform = `rotate(${next}deg)`;
      // 拨片被钉子顶起后弹回
      if (flapper.current) {
        if (hit && t - lastTick > 45) {
          lastTick = t;
          live.current.onTick?.();
        }
        const k = Math.max(0, 1 - (t - lastTick) / 110);
        flapper.current.style.transform = `rotate(${-22 * k}deg)`;
      }
      if (t - t0 < durationMs) id = requestAnimationFrame(frame);
      else if (flapper.current) flapper.current.style.transform = 'rotate(0deg)';
    };
    id = requestAnimationFrame(frame);
    return () => cancelAnimationFrame(id);
  }, [target, durationMs, simple]);

  return (
    <svg data-testid="wheel" data-spinning={spinning} viewBox="0 0 400 400" style={{ height: '100%', maxWidth: '100%', textShadow: 'none', filter: 'drop-shadow(0 8px 18px rgba(0,0,0,0.45))' }}>
      <style>{`@keyframes wheel-bulb{0%,49%{fill:#fff8c9}50%,100%{fill:#ffb300}}`}</style>
      <defs>
        <radialGradient id="wheel-rim" cx="50%" cy="50%" r="50%">
          <stop offset="82%" stopColor="#a80f0f" />
          <stop offset="92%" stopColor="#e5332a" />
          <stop offset="100%" stopColor="#8f0b0b" />
        </radialGradient>
        <linearGradient id="wheel-gold" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#fff1a8" />
          <stop offset="50%" stopColor="#f0b429" />
          <stop offset="100%" stopColor="#c98a0c" />
        </linearGradient>
      </defs>

      <circle cx={C} cy={C} r={197} fill="url(#wheel-gold)" />
      <circle cx={C} cy={C} r={191} fill="url(#wheel-rim)" />
      <circle cx={C} cy={C} r={164} fill="url(#wheel-gold)" />

      <g ref={rotor} style={{ transform: `rotate(${deg.current}deg)`, transformOrigin: `${C}px ${C}px` }}>
        {sectors.map((s, i) => {
          const a = arcs[i];
          if (!a || a.span <= 0) return null;
          const light = i % 2 === 0;
          const fill = s.blank ? '#8d6e63' : light ? '#fff5d6' : '#d7261e';
          const color = s.blank || !light ? '#ffe9a6' : '#b80f0a';
          const chars = Array.from(s.label).slice(0, 4);
          const size = chars.length > 3 || a.span < 26 ? 15 : 20;
          return (
            <g key={i}>
              <path d={sector(a, 158)} fill={fill} stroke="#f0b429" strokeWidth={2.5} />
              <g transform={`rotate(${a.start + a.span / 2} ${C} ${C})`} fill={color} fontWeight={800} textAnchor="middle">
                {chars.map((ch, j) => <text key={j} x={C} y={64 + j * (size + 1)} fontSize={size}>{ch}</text>)}
              </g>
            </g>
          );
        })}
        {arcs.map((a, i) => a.span > 0 && <circle key={i} cx={point(157, a.start)[0]} cy={point(157, a.start)[1]} r={4.5} fill="#fff1a8" stroke="#8f0b0b" />)}
      </g>

      {Array.from({ length: BULBS }, (_, i) => {
        const [x, y] = point(178, (i * 360) / BULBS);
        return (
          <circle key={i} cx={x} cy={y} r={6} fill={i % 2 ? '#ffb300' : '#fff8c9'} stroke="#7a0c0c" strokeWidth={1}
            style={simple ? undefined : { animation: `wheel-bulb ${spinning ? 0.35 : 1.2}s steps(1) infinite`, animationDelay: i % 2 ? `${spinning ? -0.175 : -0.6}s` : '0s' }} />
        );
      })}

      {/* 指针固定在顶部外圈，向下指入盘面 */}
      <path ref={flapper} d={`M${C - 15},6 L${C + 15},6 L${C},62 Z`} fill="url(#wheel-gold)" stroke="#8f0b0b" strokeWidth={2.5} style={{ transformOrigin: `${C}px 14px` }} />
      <circle cx={C} cy={14} r={6} fill="#8f0b0b" />

      {/* 中心徽记（装饰，不是按钮） */}
      <circle cx={C} cy={C} r={34} fill="url(#wheel-gold)" stroke="#8f0b0b" strokeWidth={2} />
      <text x={C} y={C + 12} textAnchor="middle" fontSize={34} fontWeight={800} fill="#a80f0f">福</text>
    </svg>
  );
}
