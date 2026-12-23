import { invoke } from '@tauri-apps/api/core';
import { ApiError, unwrap, type ApiResponse } from './envelope';
import { isSystemCode, reportError } from '../utils/errors';

/** 调用后端命令并解包统一包络。入参必须是纯 JSON（红线 T4）。系统类故障附带错误编号并落日志。 */
export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  let res: ApiResponse<T>;
  try {
    res = await invoke<ApiResponse<T>>(cmd, args);
  } catch (e) {
    const id = reportError('invoke', e, cmd, 'IPC');
    throw new ApiError('IPC', `与后台通信没有成功，您的数据不受影响。请重试；若反复出现，请把错误编号 ${id} 告诉维护人员。`, null);
  }
  try {
    return unwrap(res);
  } catch (e) {
    if (e instanceof ApiError && isSystemCode(e.code)) {
      const id = reportError('command', e, cmd, e.code);
      throw new ApiError(e.code, `${e.message}（错误编号 ${id}）`, e.detail);
    }
    throw e;
  }
}

export interface Hello {
  name: string;
  version: string;
}

export interface User {
  id: number;
  username: string;
  displayName: string;
  roleCode: string;
  mustChangePwd: boolean;
}

/** `permissions` 是后端展开继承后的有效权限，前端只做显隐判断。 */
export interface Me {
  user: User;
  permissions: string[];
}

export interface LoginResult extends Me {
  token: string;
}

export interface FirstRun {
  username: string | null;
  initialPassword: string | null;
  recoveryCode: string | null;
}

export interface BootInfo {
  needRecovery: boolean;
  keyringDegraded: boolean;
  firstRun: FirstRun | null;
}

export const appHello = () => call<Hello>('app_hello_cmd');
export const appBootInfo = () => call<BootInfo>('app_boot_info');
export const appAckFirstRun = () => call<null>('app_ack_first_run');
export const keyRecover = (code: string) => call<null>('key_recover', { code });

export const authLogin = (username: string, password: string) =>
  call<LoginResult>('auth_login', { args: { username, password, windowKind: 'admin' } });
export const authLogout = (token: string) => call<null>('auth_logout', { token });
export const authMe = (token: string) => call<Me>('auth_me', { token });
export const authChangePassword = (token: string, old: string, next: string) =>
  call<LoginResult>('auth_change_password', { token, old, new: next });
