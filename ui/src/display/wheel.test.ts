import { describe, expect, it } from 'vitest';
import { wheelTarget } from './Wheel';

describe('wheelTarget', () => {
  it('每次都向前转至少指定圈数，并停在奖项扇区内', () => {
    let deg = 0;
    for (let spin = 1; spin <= 12; spin += 1) {
      const next = wheelTarget(deg, spin, 5);
      expect(next - deg).toBeGreaterThan(4 * 360);
      // 指针（顶部）下的扇区编号为偶数，且不压在分界线上
      const under = (((-next % 360) + 360) % 360) / 45;
      expect(Math.round(under) % 2).toBe(0);
      expect(Math.abs(under - Math.round(under)) * 45).toBeLessThan(15);
      deg = next;
    }
  });
});
