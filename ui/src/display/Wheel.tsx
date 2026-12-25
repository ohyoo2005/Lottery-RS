import { useEffect, useRef, useState } from 'react';

/**
 * 传统中式大转盘（结构参考 lucky-canvas：外环 / 扇区 / 中心按钮，自绘 SVG，未引入该库）。
 * 纯表演：中奖结果早已在事务里确定（红线 F2），这里不含任何随机数（红线 T1），
 * 指针停在“本轮奖项”扇区上，随后由舞台公布名单。
 */
const SECTORS = 8;
const STEP = 360 / SECTORS;
const WORDS = ['福', '禄', '寿', '喜'];
const BULBS = 24;
const C = 200;

const point = (r: number, deg: number): [number, number] => {
  const a = ((deg - 90) * Math.PI) / 180;
  return [C + r * Math.cos(a), C + r * Math.sin(a)];
};

const sector = (i: number, r: number): string => {
  const [x1, y1] = point(r, i * STEP - STEP / 2);
  const [x2, y2] = point(r, i * STEP + STEP / 2);
  return `M${C},${C} L${x1},${y1} A${r},${r} 0 0 1 ${x2},${y2} Z`;
};

/** 第 n 次转动的终点角度：停在偶数（奖项名）扇区内，偏移量随次数变化，看起来不呆板。 */
export function wheelTarget(prev: number, spin: number, turns: number): number {
  const index = (spin % (SECTORS / 2)) * 2;
  const offset = ((spin * 7) % 21) - 10;
  return (Math.ceil(prev / 360) + turns) * 360 - index * STEP + offset;
}

export default function Wheel({ prizeName, spinning, spinMs, simple }: { prizeName: string; spinning: boolean; spinMs: number; simple: boolean }) {
  const [deg, setDeg] = useState(0);
  const spins = useRef(0);
  const duration = Math.max(600, spinMs - 700);

  useEffect(() => {
    if (!spinning) return;
    // 先让静止状态画出来，下一帧再改角度，过渡动画才会生效
    const id = window.setTimeout(() => {
      spins.current += 1;
      setDeg((d) => wheelTarget(d, spins.current, simple ? 3 : Math.max(5, Math.round(duration / 600))));
    }, 30);
    return () => window.clearTimeout(id);
  }, [spinning, duration, simple]);

  const label = Array.from(prizeName || '大奖').slice(0, 4);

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

      {/* 外圈红框与金边 */}
      <circle cx={C} cy={C} r={197} fill="url(#wheel-gold)" />
      <circle cx={C} cy={C} r={191} fill="url(#wheel-rim)" />
      <circle cx={C} cy={C} r={164} fill="url(#wheel-gold)" />

      {/* 转动部分 */}
      <g style={{ transform: `rotate(${deg}deg)`, transformOrigin: `${C}px ${C}px`, transition: spinning ? `transform ${duration}ms cubic-bezier(0.15, 0.7, 0.1, 1)` : 'none' }}>
        {Array.from({ length: SECTORS }, (_, i) => {
          const isPrize = i % 2 === 0;
          const color = isPrize ? '#b80f0a' : '#ffe9a6';
          return (
            <g key={i}>
              <path d={sector(i, 158)} fill={isPrize ? '#fff5d6' : '#d7261e'} stroke="#f0b429" strokeWidth={2.5} />
              <g transform={`rotate(${i * STEP} ${C} ${C})`} fill={color} fontWeight={800} textAnchor="middle">
                {isPrize
                  ? label.map((ch, j) => <text key={j} x={C} y={(label.length > 3 ? 62 : 67) + j * (label.length > 3 ? 17 : 21)} fontSize={label.length > 3 ? 16 : 20}>{ch}</text>)
                  : <text x={C} y={98} fontSize={34}>{WORDS[(i - 1) / 2]}</text>}
              </g>
              <circle cx={point(150, i * STEP + STEP / 2)[0]} cy={point(150, i * STEP + STEP / 2)[1]} r={3.5} fill="#f0b429" />
            </g>
          );
        })}
      </g>

      {/* 彩灯 */}
      {Array.from({ length: BULBS }, (_, i) => {
        const [x, y] = point(178, (i * 360) / BULBS);
        return (
          <circle key={i} cx={x} cy={y} r={6} fill={i % 2 ? '#ffb300' : '#fff8c9'} stroke="#7a0c0c" strokeWidth={1}
            style={simple ? undefined : { animation: `wheel-bulb ${spinning ? 0.35 : 1.2}s steps(1) infinite`, animationDelay: i % 2 ? `${spinning ? -0.175 : -0.6}s` : '0s' }} />
        );
      })}

      {/* 中心按钮与指针 */}
      <path d={`M${C},${C - 74} L${C - 20},${C - 34} L${C + 20},${C - 34} Z`} fill="url(#wheel-gold)" stroke="#8f0b0b" strokeWidth={2.5} />
      <circle cx={C} cy={C} r={48} fill="url(#wheel-gold)" stroke="#8f0b0b" strokeWidth={2} />
      <circle cx={C} cy={C} r={38} fill="#d7261e" stroke="#fff1a8" strokeWidth={2} />
      <text x={C} y={C + 10} textAnchor="middle" fontSize={28} fontWeight={800} fill="#fff1a8">抽奖</text>
    </svg>
  );
}
