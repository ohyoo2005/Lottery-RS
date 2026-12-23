import { describe, expect, it } from 'vitest';
import { stageLayout, winnerSize } from './layout';
import { themeNotes } from './sound';

describe('舞台自适应', () => {
  it('内嵌预览按宽度等比缩放', () => {
    expect(stageLayout(640, 0, false)).toEqual({ scale: 0.5, innerW: 1280, innerH: 720, outerH: 360 });
  });
  it('全屏时铺满任意比例的屏幕', () => {
    for (const [w, h] of [[1920, 1080], [1024, 768], [2560, 1080], [800, 1200]] as const) {
      const l = stageLayout(w, h, true);
      expect(l.innerW * l.scale).toBeCloseTo(w);
      expect(l.innerH * l.scale).toBeCloseTo(h);
      expect(l.innerW).toBeGreaterThanOrEqual(1280 - 0.001);
      expect(l.innerH).toBeGreaterThanOrEqual(720 - 0.001);
    }
  });
  it('人数越多卡片越小', () => {
    expect(winnerSize(1).name).toBeGreaterThan(winnerSize(10).name);
    expect(winnerSize(30).name).toBeGreaterThan(winnerSize(100).name);
  });
});

describe('合成音效主题', () => {
  it('三种主题都有滚动音与开奖音', () => {
    for (const t of ['classic', 'electronic', 'drum']) {
      expect(themeNotes(t).tick.len).toBeGreaterThan(0);
      expect(themeNotes(t).win.length).toBeGreaterThan(2);
    }
    expect(themeNotes('未知')).toEqual(themeNotes('classic'));
  });
});
