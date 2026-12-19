import { describe, expect, it } from 'vitest';
import { ApiError, unwrap } from './envelope';

describe('unwrap', () => {
  it('成功包络返回 data', () => {
    expect(unwrap({ ok: true, data: 42 })).toBe(42);
  });

  it('失败包络抛出带错误码的 ApiError', () => {
    try {
      unwrap({ ok: false, code: 'E4002', msg: '名单池人数不足，请补充名单。', detail: null });
      expect.unreachable();
    } catch (e) {
      expect(e).toBeInstanceOf(ApiError);
      expect((e as ApiError).code).toBe('E4002');
    }
  });
});
