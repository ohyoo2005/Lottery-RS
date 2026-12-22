// 用户与角色管理命令封装（对应 crates/ipc/src/admin_cmds.rs）。
import { call } from './client';
import { getToken } from './session';

const c = <T>(cmd: string, args: Record<string, unknown> = {}) => call<T>(cmd, { token: getToken() ?? '', ...args });

export interface UserView {
  id: number;
  username: string;
  displayName: string;
  roleCode: string;
  roleName: string;
  status: number;
  mustChangePwd: boolean;
  lastLoginAt: number | null;
}
export interface RoleView {
  id: number;
  code: string;
  name: string;
  permissions: string[];
  remark: string;
  isSystem: boolean;
  userCount: number;
}
export interface Cred { id: number; initialPassword: string }

export const userList = () => c<UserView[]>('user_list');
export const roleList = () => c<RoleView[]>('role_list');
export const userCreate = (username: string, displayName: string, roleCode: string) =>
  c<Cred>('user_create', { req: { username, displayName, roleCode } });
export const userUpdate = (id: number, displayName: string, roleCode: string, status: number) =>
  c<null>('user_update', { req: { id, displayName, roleCode, status } });
export const userResetPassword = (id: number) => c<Cred>('user_reset_password', { id });
export const userDelete = (id: number) => c<null>('user_delete', { id });
export const roleUpsert = (r: { id?: number; code: string; name: string; permissions: string[]; remark: string }) =>
  c<number>('role_upsert', { req: r });
export const roleDelete = (id: number) => c<null>('role_delete', { id });
