// M4 治理命令封装（对应 crates/ipc/src/ops_cmds.rs）。
import { call } from './client';
import { getToken } from './session';
import type { FileDto, Page } from './prep';

const t = () => getToken() ?? '';
const c = <T>(cmd: string, args: Record<string, unknown> = {}) => call<T>(cmd, { token: t(), ...args });

export const CLAIM_LABEL = ['待领取', '已领取', '已弃奖', '已作废'];

export interface WinRecord {
  id: number;
  roundId: number;
  roundName: string;
  activityId: number;
  prizeName: string;
  staffNo: string;
  name: string;
  department: string;
  seq: number;
  claimCode: string;
  claimStatus: number;
  claimedAt: number | null;
  claimOperator: string | null;
  forfeitReason: string | null;
  voidReason: string | null;
  isFixed: boolean;
  drawTime: number;
}
export interface RecordFilter {
  activityId?: number;
  prizeId?: number;
  claimStatus?: number;
  keyword?: string;
}
export interface Stats {
  total: number;
  claimed: number;
  pending: number;
  forfeited: number;
  voided: number;
  claimRate: number;
}
export interface ClaimReport {
  ok: number[];
  failed: { id: number; code: string; msg: string }[];
}
export interface AuditItem {
  seq: number;
  ts: number;
  username: string;
  action: string;
  targetKind: string;
  targetId: string;
  detail: unknown;
  hash: string;
}
export interface AuditFilter {
  action?: string;
  username?: string;
  from?: number;
  to?: number;
}
export interface BackupRecord {
  id: number;
  createdAt: number;
  kind: number;
  filePath: string;
  fileSize: number;
  sha256: string;
  schemaVersion: number;
  isEncrypted: boolean;
  rowsSummary: Record<string, number>;
  status: number;
  remark: string;
  fileExists: boolean;
}
export interface Check {
  key: string;
  label: string;
  level: 'ok' | 'warn' | 'error';
  detail: string;
}
export interface SysInfo {
  version: string;
  schemaVersion: number;
  dbBytes: number;
  freeBytes: number | null;
  auditCount: number;
  keyringDegraded: boolean;
}
export interface RecoverNote {
  quarantined: string;
  restoredFrom: string;
  backupCreatedAt: number;
}

export const winSearch = (query: string, exact: boolean, activityId?: number) => c<WinRecord[]>('win_search', { query, exact, activityId });
export const recordPage = (filter: RecordFilter, page: number, size: number) => c<Page<WinRecord>>('record_page', { filter, page, size });
export const recordStats = (activityId?: number) => c<Stats>('record_stats', { activityId });
export const winClaim = (ids: number[], operator: string) => c<ClaimReport>('win_claim', { ids, operator });
export const winForfeit = (id: number, reason: string) => c<null>('win_forfeit', { id, reason });
export const winVoid = (id: number, reason: string) => c<null>('win_void', { id, reason });
export const winExportLedger = (activityId: number, unclaimedOnly: boolean) => c<FileDto>('win_export_ledger', { activityId, unclaimedOnly });
export const fairnessReport = (activityId: number) => c<FileDto>('fairness_report', { activityId });

export const auditPage = (filter: AuditFilter, page: number, size: number) => c<Page<AuditItem>>('audit_page', { filter, page, size });
export const auditActions = () => c<string[]>('audit_actions');
export const auditExport = (filter: AuditFilter) => c<FileDto>('audit_export', { filter });
export const auditVerifyChain = () => c<{ checked: number; brokenAt: number | null; ok: boolean }>('audit_verify_chain');

export const backupCreate = (encrypt: boolean, passphrase?: string, targetDir?: string) =>
  c<number>('backup_create', { encrypt, passphrase: passphrase ?? null, targetDir: targetDir ?? null });
export const backupList = () => c<BackupRecord[]>('backup_list');
export const backupVerify = (id?: number, filePath?: string, passphrase?: string) =>
  c<{ shaOk: boolean | null; integrityOk: boolean; schemaVersion: number; encrypted: boolean }>('backup_verify', {
    id: id ?? null,
    filePath: filePath ?? null,
    passphrase: passphrase ?? null,
  });
export const backupRestore = (filePath: string, passphrase: string | undefined, confirmText: string) =>
  c<{ schemaVersion: number; protectBackupId: number }>('backup_restore', { filePath, passphrase: passphrase ?? null, confirmText });
export const backupPrune = () => c<number>('backup_prune');
export const dataReset = (scope: 'business' | 'all', confirmText: string, reason: string, admin: { username: string; password: string }) =>
  c<number>('data_reset', { scope, confirmText, reason, admin });

export const sysInfo = () => c<SysInfo>('sys_info');
export const sysHealth = () => c<Check[]>('sys_health');
export const sysRecoverNote = () => c<RecoverNote | null>('sys_recover_note');

export const sysAlerts = () => c<string[]>('sys_alerts');
export const sysAlertsClear = () => c<null>('sys_alerts_clear');
/** 系统“选择目录”对话框；取消返回 null。 */
export const pickFolder = () => call<string | null>('pick_folder', {});
