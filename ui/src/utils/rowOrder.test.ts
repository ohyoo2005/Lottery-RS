import { describe, expect, it } from 'vitest';
import { moveTo } from './rowOrder';

describe('moveTo', () => {
  it('往下拖放到目标行的位置', () => expect(moveTo([1, 2, 3, 4], 1, 3)).toEqual([2, 3, 1, 4]));
  it('往上拖放到目标行的位置', () => expect(moveTo([1, 2, 3, 4], 4, 2)).toEqual([1, 4, 2, 3]));
  it('原地放下或找不到行时不变', () => {
    expect(moveTo([1, 2], 1, 1)).toEqual([1, 2]);
    expect(moveTo([1, 2], 9, 1)).toEqual([1, 2]);
  });
});
