import { beforeEach, describe, expect, it } from 'vitest';
import { can, clearSession, getToken, setSession } from './session';

describe('session（仅内存）', () => {
  beforeEach(clearSession);

  it('设置后可取令牌并判断权限', () => {
    setSession('tok', ['lottery:draw', 'participant:import']);
    expect(getToken()).toBe('tok');
    expect(can('participant:import')).toBe(true);
    expect(can('strategy:fixed')).toBe(false);
  });

  it('清除后令牌与权限全部失效', () => {
    setSession('tok', ['lottery:draw']);
    clearSession();
    expect(getToken()).toBeNull();
    expect(can('lottery:draw')).toBe(false);
  });
});
