import { message } from 'antd';
import { ApiError } from '../api/envelope';
import { isBenignRejection, reportError } from './errors';

/** 兜底捕获没有被页面处理的异常：记录现场，并给用户一句安心且可操作的话。 */
export function installGlobalErrorHandlers(): void {
  const handle = (source: string, reason: unknown) => {
    if (isBenignRejection(reason)) return;
    message.destroy();
    if (reason instanceof ApiError) {
      message.error(reason.message);
      return;
    }
    const id = reportError(source, reason);
    message.error(`刚才的操作没有完成，已保存的数据不受影响。请重试；若反复出现，请把错误编号 ${id} 告诉维护人员。`);
  };
  window.addEventListener('error', (e) => handle('window', e.error ?? e.message));
  window.addEventListener('unhandledrejection', (e) => {
    e.preventDefault();
    handle('promise', e.reason);
  });
}
