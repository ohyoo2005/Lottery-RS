import { describe, expect, it } from 'vitest';
import { angleAt, BOUNDARY_GAP, layoutSectors, OVERSHOOT, pegsCrossed, stopAngle } from './motion';
import { allocateCells, nameSectors, paginateHonor, sectorsBeforeTurn } from './motion';

describe('阻尼转动', () => {
  it('起点终点正确，末段略微越过后回摆', () => {
    expect(angleAt(0, 10, 2000)).toBe(10);
    expect(angleAt(1, 10, 2000)).toBeCloseTo(2000);
    const tail = Array.from({ length: 200 }, (_, i) => angleAt(0.85 + i * 0.00075, 10, 2000));
    expect(Math.max(...tail)).toBeGreaterThan(2000);
    expect(Math.max(...tail)).toBeLessThanOrEqual(2000 + OVERSHOOT + 1e-9);
    expect(Math.min(...tail.slice(100))).toBeLessThan(2000);
  });
  it('停点落在目标扇区内且离分界线有余量（不制造“差一点”）', () => {
    const s = layoutSectors([10, 40, 1], 18);
    let deg = 0;
    for (let spin = 1; spin <= 30; spin += 1) {
      const i = spin % 3;
      const next = stopAngle(s, i, deg, spin, 5);
      expect(next - deg).toBeGreaterThan(4 * 360);
      const under = ((-next % 360) + 360) % 360;
      const rel = ((under - s[i]!.start) % 360 + 360) % 360;
      expect(rel).toBeGreaterThanOrEqual(BOUNDARY_GAP - 1e-6);
      expect(rel).toBeLessThanOrEqual(s[i]!.span - BOUNDARY_GAP + 1e-6);
      deg = next;
    }
  });
  it('扇区按剩余数量分配并保证可读的最小角度；没有剩余的不占位', () => {
    const s = layoutSectors([1, 0, 99], 18);
    expect(s[0]!.span).toBeCloseTo(18);
    expect(s[1]!.span).toBe(0);
    expect(s.reduce((a, x) => a + x.span, 0)).toBeCloseTo(360);
  });
  it('数出指针拨过的钉子', () => {
    const s = layoutSectors([1, 1, 1, 1], 18);
    expect(pegsCrossed(s, 0, 89)).toBe(0);
    expect(pegsCrossed(s, 0, 91)).toBe(1);
    expect(pegsCrossed(s, 0, 721)).toBe(8);
  });
});

describe('盘面数据', () => {
  it('姓名转盘：中奖人放在固定位置且只出现一次', () => {
    const { names, index } = nameSectors(['甲', '乙', '丙'], '乙', 7);
    expect(names[index]).toBe('乙');
    expect(names.filter((n) => n === '乙')).toHaveLength(1);
    expect(nameSectors(Array.from({ length: 30 }, (_, i) => `n${i}`), 'z', 3).names).toHaveLength(12);
  });
  it('抽奖品：表演时用抽取前的剩余数量', () => {
    const seg = [{ apId: 1, label: '一等奖', left: 0 }, { apId: null, label: '谢谢参与', left: 3 }];
    expect(sectorsBeforeTurn(seg, 1).map((s) => s.left)).toEqual([1, 3]);
    expect(sectorsBeforeTurn(seg, null).map((s) => s.left)).toEqual([0, 4]);
  });
  it('九宫格按剩余比例分格，有剩余的至少一格', () => {
    const count = (w: number[]) => w.map((_, i) => allocateCells(w).filter((x) => x === i).length);
    expect(count([1, 3])).toEqual([2, 6]);
    expect(count([1, 0, 99])).toEqual([1, 0, 7]);
    expect(allocateCells([0, 0])).toEqual([]);
  });
  it('榜单分页：按奖项分组，跨页时带上奖项名', () => {
    const w = (n: number) => Array.from({ length: n }, (_, i) => ({ name: `人${i}`, department: '', staffNo: null }));
    const pages = paginateHonor([{ prizeName: '一等奖', winners: w(3) }, { prizeName: '二等奖', winners: w(30) }], 24);
    expect(pages).toHaveLength(2);
    expect(pages[0]!.map((g) => g.winners.length)).toEqual([3, 21]);
    expect(pages[1]![0]).toMatchObject({ prizeName: '二等奖' });
  });
});
