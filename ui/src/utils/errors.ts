// 异常编号与事故现场记录：前端异常写入本机运行日志（后端再脱敏一次），界面只给用户看编号与下一步。
import { invoke } from '@tauri-apps/api/core';

let seq = 0;

/** 可口述的错误编号：时间（36 进制）+ 序号；不使用随机数。 */
export function newIncident(now: number = Date.now()): string {
  seq = (seq + 1) % 100;
  return `${now.toString(36).toUpperCase()}-${seq}`;
}

/** 异常类型、消息与前几帧调用栈；不包含任何表单数据。 */
export function describeError(e: unknown): string {
  if (e instanceof Error) {
    const stack = (e.stack ?? '').split('\n').slice(1, 6).map((s) => s.trim()).join(' | ');
    return `${e.name}: ${e.message} ${stack}`.trim();
  }
  return typeof e === 'string' ? e : Object.prototype.toString.call(e);
}

/** 写一条 client_error 日志并返回错误编号；记录失败不影响界面。 */
export function reportError(source: string, e: unknown, cmd = '', code = ''): string {
  const incident = newIncident();
  try {
    void invoke('client_log', {
      source, incident, cmd, code,
      // 业务错误文案可能含业务内容，只记错误码
      message: source === 'command' ? '' : describeError(e),
    }).catch(() => undefined);
  } catch {
    // 不在 Tauri 环境（单元测试）
  }
  return incident;
}

/** 需要给维护人员留编号的系统类错误：加密/数据、运行时与磁盘读写。 */
export function isSystemCode(code: string): boolean {
  return /^E[56]/.test(code) || code === 'E1008';
}

/** 表单校验未通过、用户取消等“正常的拒绝”，不当作故障。 */
export function isBenignRejection(reason: unknown): boolean {
  if (typeof reason !== 'object' || reason === null) return false;
  if ('errorFields' in reason) return true;
  return reason instanceof Error && reason.message === 'empty';
}
