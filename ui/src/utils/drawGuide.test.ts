import { describe, expect, it } from 'vitest';
import { drawGuide } from './drawGuide';
import type { ActivityDetail } from '../api/prep';
import type { Round } from '../api/round';

const act = (status = 1, remaining = 3, redrawQty = 0, memberCount = 8) => ({
  status, memberCount, prizes: [{ apId: 1, prizeName: '一等奖', remainingQty: remaining, redrawQty }],
}) as unknown as ActivityDetail;
const round = (status: number, extra: Partial<Round> = {}) => ({ id: 1, apId: 1, name: 'R', status, batchSize: 2, remainingQty: 3, drawnCount: 0, ...extra }) as Round;
const kind = (a: ActivityDetail | null, r: Round[]) => drawGuide(a, r).action?.kind;

describe('drawGuide', () => {
  it('按状态机给出唯一的下一步', () => {
    expect(kind(null, [])).toBeUndefined();
    expect(kind(act(0), [])).toBe('activate');
    expect(kind(act(1), [])).toBe('create');
    expect(kind(act(1), [round(0)])).toBe('freeze');
    expect(kind(act(1), [round(1)])).toBe('start');
    expect(kind(act(1), [round(2)])).toBe('draw');
    expect(kind(act(1), [round(2, { remainingQty: 0 })])).toBe('finish');
    expect(kind(act(1), [round(3)])).toBe('confirm');
    expect(kind(act(1, 0, 1), [round(4)])).toBe('redraw');
  });
  it('暂停的活动提示恢复；抽完后引导去收尾归档', () => {
    expect(drawGuide(act(2), []).button).toBe('恢复活动');
    expect(drawGuide(act(1, 0), [round(4)]).detail).toContain('收尾归档');
  });
  it('缺少配置或活动结束时说明原因', () => {
    expect(drawGuide(act(1, 3, 0, 0), []).title).toContain('名单池是空的');
    expect(drawGuide(act(3), []).action).toBeUndefined();
    expect(drawGuide(act(1, 0), [round(4)]).tone).toBe('success');
    expect(kind(act(1, 1), [round(0, { remainingQty: 1 })])).toBe('edit');
  });
});
