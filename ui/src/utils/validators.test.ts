import { describe, expect, it } from 'vitest';
import { RE, cleanClaimCode, cleanMultiline, cleanPhone, cleanStaffNo, cleanText, cleanUsername, tagRules } from './validators';
import { isBenignRejection, isSystemCode, newIncident } from './errors';

describe('输入过滤', () => {
  it('手机号只留 11 位数字', () => {
    expect(cleanPhone('+86 138-1234-5678')).toBe('13812345678');
    expect(cleanPhone("abc' OR 1=1 --")).toBe('11');
    expect(cleanPhone('138123456789999')).toBe('13812345678');
    expect(RE.phone.test('13812345678')).toBe(true);
    expect(RE.phone.test('12812345678')).toBe(false);
  });
  it('工号、账号、确认码只留允许的字符', () => {
    expect(cleanStaffNo('E-001_a.b;DROP TABLE')).toBe('E-001_a.bDROPTABLE');
    expect(cleanUsername('张admin!')).toBe('admin');
    expect(cleanClaimCode('mig-001 x')).toBe('MIG001X');
  });
  it('文字去掉可用于拼接脚本/语句的符号，保留正常内容', () => {
    expect(cleanText('O\'Brien·张（研发） <script>;"')).toBe("O'Brien·张（研发） script");
    expect(cleanMultiline('第一行\n第二行<b>')).toBe('第一行\n第二行b');
  });
  it('标签数量与长度', async () => {
    const run = (v: string[]) => tagRules[0]!.validator(null, v);
    await expect(run(['a'])).resolves.toBeUndefined();
    await expect(run(['<x>'])).rejects.toThrow();
    await expect(run(Array.from({ length: 11 }, (_, i) => `t${i}`))).rejects.toThrow();
  });
});

describe('异常处理', () => {
  it('错误编号互不相同', () => {
    expect(newIncident(1)).not.toBe(newIncident(1));
  });
  it('区分系统故障与正常拒绝', () => {
    expect(isSystemCode('E6003')).toBe(true);
    expect(isSystemCode('E1001')).toBe(false);
    expect(isBenignRejection({ errorFields: [] })).toBe(true);
    expect(isBenignRejection(new Error('boom'))).toBe(false);
  });
});
