// 舞台动画的纯计算：阻尼曲线、扇区布局、停点。结果早已确定（红线 F2），这里不含随机数（红线 T1）。
import type { HonorGroup, Segment } from '../api/round';

/** 末段越过终点的角度；必须小于停点与分界线的最小距离。 */
export const OVERSHOOT = 3;
/** 停点离扇区分界线的最小角度：不让指针停在“差一点”的位置。 */
export const BOUNDARY_GAP = 8;
const SETTLE_AT = 0.86;

/** t∈[0,1]：先快后慢，略过终点，再衰减回摆。 */
export function angleAt(t: number, from: number, to: number): number {
  if (t <= 0) return from;
  if (t >= 1) return to;
  if (t < SETTLE_AT) return from + (to + OVERSHOOT - from) * (1 - (1 - t / SETTLE_AT) ** 4);
  const u = (t - SETTLE_AT) / (1 - SETTLE_AT);
  return to + OVERSHOOT * (1 - u) ** 2 * Math.cos(u * Math.PI * 2.5);
}

export interface Arc { start: number; span: number }

/** 按权重分配角度；非零扇区至少 minSpan 度。0 度位于指针处，顺时针排列。 */
export function layoutSectors(weights: number[], minSpan: number): Arc[] {
  const live = weights.filter((w) => w > 0).length;
  const min = Math.min(minSpan, 360 / Math.max(1, live));
  const small = new Set<number>();
  for (;;) {
    const free = 360 - small.size * min;
    const total = weights.reduce((a, w, i) => a + (small.has(i) ? 0 : w), 0);
    const next = weights.findIndex((w, i) => w > 0 && !small.has(i) && (w / total) * free < min - 1e-9);
    if (next < 0) {
      let at = 0;
      return weights.map((w, i) => {
        const span = w <= 0 ? 0 : small.has(i) ? min : (w / total) * free;
        const arc = { start: at, span };
        at += span;
        return arc;
      });
    }
    small.add(next);
  }
}

/** 从当前角度 prev 再转至少 turns 圈，使第 index 个扇区停在指针下。偏移随次数变化但可复现。 */
export function stopAngle(arcs: Arc[], index: number, prev: number, spin: number, turns: number): number {
  const a = arcs[index] ?? { start: 0, span: 360 };
  const room = Math.max(0, a.span / 2 - BOUNDARY_GAP);
  const offset = (((spin * 7) % 9) / 8 - 0.5) * 2 * room;
  const under = a.start + a.span / 2 + offset;
  return (Math.ceil(prev / 360) + turns) * 360 + ((360 - under) % 360);
}

/** 转盘从 from 转到 to 的过程中，指针拨过了几个分界钉。 */
export function pegsCrossed(arcs: Arc[], from: number, to: number): number {
  if (to <= from) return 0;
  return arcs.filter((a) => a.span > 0).reduce((n, a) => n + Math.floor((to + a.start) / 360) - Math.floor((from + a.start) / 360), 0);
}

/** 姓名转盘的扇区：真实候选人里取至多 11 位，再放入中奖人。 */
export function nameSectors(candidates: string[], winner: string, seq: number, max = 12): { names: string[]; index: number } {
  const others = candidates.filter((n) => n !== winner).slice(0, max - 1);
  const index = (seq * 5) % (others.length + 1);
  return { names: [...others.slice(0, index), winner, ...others.slice(index)], index };
}

/** 抽奖品表演时展示“抽取前”的盘面，即把本次抽走的那张签加回去。 */
export function sectorsBeforeTurn(segments: Segment[], apId: number | null): Segment[] {
  return segments.map((s) => (s.apId === apId ? { ...s, left: s.left + 1 } : s));
}

/** 榜单分页：每页最多 perPage 个姓名。 */
export function paginateHonor(groups: HonorGroup[], perPage: number): HonorGroup[][] {
  const pages: HonorGroup[][] = [];
  let page: HonorGroup[] = [];
  let used = 0;
  for (const g of groups) {
    for (let i = 0; i < g.winners.length;) {
      if (used >= perPage) {
        pages.push(page);
        page = [];
        used = 0;
      }
      const part = g.winners.slice(i, i + perPage - used);
      page.push({ prizeName: g.prizeName, winners: part });
      used += part.length;
      i += part.length;
    }
  }
  if (page.length > 0) pages.push(page);
  return pages;
}

/** 把 n 个格子按权重分给各项（每个有剩余的项至少 1 格），同类尽量分散；返回每格对应的下标。 */
export function allocateCells(weights: number[], n = 8): number[] {
  const total = weights.reduce((a, w) => a + Math.max(0, w), 0);
  if (total === 0) return [];
  const count: number[] = weights.map((w) => (w > 0 ? 1 : 0));
  for (let used = count.reduce((a, b) => a + b, 0); used < n; used += 1) {
    let best = 0;
    let lack = -Infinity;
    weights.forEach((w, i) => {
      const d = (w / total) * n - (count[i] ?? 0);
      if (w > 0 && d > lack) {
        lack = d;
        best = i;
      }
    });
    count[best] = (count[best] ?? 0) + 1;
  }
  // 按“应出现的位置”排序，让同一项均匀散开
  return count
    .flatMap((c, i) => Array.from({ length: c }, (_, k) => ({ i, at: (k + 0.5) / c })))
    .sort((a, b) => a.at - b.at || a.i - b.i)
    .slice(0, n)
    .map((x) => x.i);
}
