import { describe, expect, it } from 'vitest';
import { base64ToBytes, bytesToBase64, dateStamp } from './files';

describe('files', () => {
  it('base64 往返保持字节不变（含大于分块的数据）', () => {
    const src = new Uint8Array(100_000).map((_, i) => i % 256);
    const b64 = bytesToBase64(src.buffer);
    expect(Array.from(base64ToBytes(b64))).toEqual(Array.from(src));
  });

  it('日期戳固定 8 位', () => {
    expect(dateStamp(new Date(2026, 0, 5))).toBe('20260105');
    expect(dateStamp(new Date(2026, 11, 20))).toBe('20261220');
  });
});
