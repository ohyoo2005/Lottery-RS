import { invoke } from '@tauri-apps/api/core';
import { unwrap, type ApiResponse } from './envelope';

/** 调用后端命令并解包统一包络。入参必须是纯 JSON（红线 T4）。 */
export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return unwrap(await invoke<ApiResponse<T>>(cmd, args));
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
