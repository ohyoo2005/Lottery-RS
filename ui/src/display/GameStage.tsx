import { useCallback, useEffect, useRef, useState } from 'react';
import type { BoardTurn, GameBoard } from '../api/round';
import Wheel from './Wheel';
import { PrizeGrid, PrizeReels } from './Spinners';
import { allocateCells, sectorsBeforeTurn } from './motion';
import type { StageSound } from './sound';

const VOIDED = 5;
const FINISHED = 4;

/**
 * 抽奖品盘面。盘面数据里“已抽次数”增加即表演最新一次；刚打开窗口时不补演。
 * 扇区大小与剩余签数成比例，规则与剩余数量始终公示。
 */
export default function GameStage({ game, drawMode, spinMs, simple, accent, sound }: { game: GameBoard; drawMode: number; spinMs: number; simple: boolean; accent: string; sound: () => StageSound | null }) {
  const seen = useRef<{ id: number; n: number }>({ id: game.id, n: game.turns.length });
  const [playing, setPlaying] = useState<BoardTurn | null>(null);
  const last = game.turns[game.turns.length - 1];

  useEffect(() => {
    const prev = seen.current;
    seen.current = { id: game.id, n: game.turns.length };
    const fresh = game.id === prev.id ? game.turns.length > prev.n : game.turns.length === 1;
    if (fresh && last) setPlaying(last);
  }, [game.id, game.turns.length, last]);

  useEffect(() => {
    if (!playing) return;
    sound()?.startSpin();
    const end = window.setTimeout(() => {
      sound()?.stopSpin();
      sound()?.win();
      setPlaying(null);
    }, spinMs);
    return () => {
      window.clearTimeout(end);
      sound()?.stopSpin();
    };
  }, [playing, spinMs, sound]);

  const tick = useCallback(() => sound()?.tick(), [sound]);
  const segments = playing ? sectorsBeforeTurn(game.segments, playing.apId) : game.segments;
  const live = segments.filter((s) => s.left > 0);
  const labelOf = (apId: number | null) => segments.find((s) => s.apId === apId)?.label ?? '谢谢参与';
  const index = playing ? live.findIndex((s) => s.apId === playing.apId) : -1;
  const motion = Math.max(600, spinMs - 900);

  let body;
  if (game.status === VOIDED) {
    body = <div style={{ fontSize: 40 }}>本场已作废，将重新抽取</div>;
  } else if (playing && drawMode === 2 && live.length <= 8) {
    // 超过 8 种结果时九宫格放不下，改用转盘
    // 八格按剩余比例分配；结果在多个同类格里按序号轮换
    const slots = allocateCells(live.map((s) => s.left));
    const hits = slots.flatMap((v, i) => (v === index ? [i] : []));
    body = <PrizeGrid cells={slots.map((i) => live[i]?.label ?? '')} target={hits[playing.seq % Math.max(1, hits.length)] ?? 0} durationMs={motion} accent={accent} onTick={tick} />;
  } else if (playing && drawMode === 3) {
    body = <PrizeReels labels={live.map((s) => s.label)} result={labelOf(playing.apId)} durationMs={motion} accent={accent} onTick={tick} />;
  } else if (playing || game.turns.length === 0) {
    body = <Wheel sectors={live.map((s) => ({ label: s.label, weight: s.left, blank: s.apId === null }))} target={playing ? index : null} durationMs={motion} simple={simple} onTick={tick} />;
  } else if (last) {
    body = (
      <div data-testid="game-result" style={{ textAlign: 'center' }}>
        <div style={{ fontSize: 44 }}>{last.name}{last.department && <span style={{ fontSize: 24, opacity: 0.85 }}>{"\u3000"}{last.department}</span>}</div>
        <div style={{ fontSize: last.apId === null ? 40 : 80, fontWeight: 800, color: accent, marginTop: 12 }}>
          {last.apId === null ? '很遗憾，本次没有中奖' : `抽中 ${last.prizeName}`}
        </div>
      </div>
    );
  }
  const done = playing ? game.turns.slice(0, -1) : game.turns;
  const won = done.filter((t) => t.apId !== null);

  return (
    <div style={{ width: '100%', height: '100%', display: 'flex', flexDirection: 'column', alignItems: 'center', gap: 8, minHeight: 0 }}>
      <div data-testid="game-legend" style={{ fontSize: 22, textAlign: 'center' }}>
        {game.name}{game.status === FINISHED ? '（本场已结束）' : ''} · 剩余：{segments.map((s) => `${s.label} ${s.left}`).join(' · ')}
      </div>
      <div style={{ flex: 1, minHeight: 0, width: '100%', display: 'flex', alignItems: 'center', justifyContent: 'center' }}>{body}</div>
      {won.length > 0 && (
        <div data-testid="game-winners" style={{ fontSize: 18, textAlign: 'center', opacity: 0.9, maxHeight: 56, overflow: 'hidden' }}>
          已中奖：{won.slice(-30).map((t) => `${t.name}（${t.prizeName}）`).join('、')}{won.length > 30 ? ` 等 ${won.length} 人` : ''}
        </div>
      )}
      <div style={{ fontSize: 14, opacity: 0.8 }}>每人一次，抽走的签不放回；扇区大小对应剩余数量 · 公平公示码 {game.seedHash.slice(0, 8)}</div>
    </div>
  );
}
