import { describe, expect, it } from 'vitest';
import { ACTION_LABEL, detailLabel, targetLabel } from './auditLabels';

const sources = import.meta.glob('../../../crates/{core,repo,ipc}/src/**/*.rs', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;

describe('审计中文', () => {
  it('后端写入的每个动作代码都有中文名（新增动作时本用例会失败）', () => {
    const codes = new Set<string>();
    for (const [path, text] of Object.entries(sources)) {
      if (path.includes('test')) continue;
      const prod = text.split('#[cfg(test)]')[0] ?? '';
      for (const m of prod.matchAll(/"((?:ACCOUNT|ACTIVITY|ADMIN|AUDIT|BACKUP|DATA|DICT|FAIRNESS|HELP|LOGIN|LOGOUT|LOTTERY|MEDIA|MIGRATION|PARTICIPANT|PASSWORD|PII|PRIVACY|PRIZE|RECORD|ROLE|ROUND|SENSITIVE|SETTING|STRATEGY|USER|WIN)(?:_[A-Z_]+)?)"/g)) {
        codes.add(m[1] as string);
      }
    }
    expect(codes.size).toBeGreaterThan(50);
    // 同样大写下划线写法但不是审计动作的常量
    const notActions = new Set(['ROUND_ID']);
    expect([...codes].filter((c) => !notActions.has(c) && !(c in ACTION_LABEL))).toEqual([]);
  });
  it('对象与详情可读', () => {
    expect(targetLabel('round', '3')).toBe('轮次 #3');
    expect(targetLabel('participant', 'batch')).toBe('人员（批量）');
    expect(targetLabel('media', 'bgm')).toBe('大屏素材（bgm）');
    expect(detailLabel('LOGIN_FAILED', { reason: 'bad_password' })).toBe('原因：密码错误');
    expect(detailLabel('ACTIVITY_STATUS_CHANGE', { from: 0, to: 1 })).toBe('原状态：草稿；新状态：进行中');
    expect(detailLabel('X', { ok: true, ids: [1, 2] })).toBe('结果：是；编号列表：1、2');
  });
});
