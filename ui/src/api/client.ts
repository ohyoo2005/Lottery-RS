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

export const appHello = () => call<Hello>('app_hello_cmd');
