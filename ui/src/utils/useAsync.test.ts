import { describe, expect, it } from 'vitest';
import { decodeFilter } from './useAsync';

describe('decodeFilter', () => {
  it('未输入搜索词（undefined）时不抛错', () => {
    expect(decodeFilter<string | undefined>(JSON.stringify([undefined]))).toBeUndefined();
    expect(decodeFilter<string>(JSON.stringify(['年会']))).toBe('年会');
    expect(decodeFilter<{ keyword?: string }>(JSON.stringify([{}]))).toEqual({});
  });
});
