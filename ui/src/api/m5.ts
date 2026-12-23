// M5 命令封装（对应 crates/ipc/src/m5_cmds.rs）：隐私合规、数据浏览、旧系统迁移、关于。
import { call } from './client';
import { getToken } from './session';
import type { Page } from './prep';

const c = <T>(cmd: string, args: Record<string, unknown> = {}) => call<T>(cmd, { token: getToken() ?? '', ...args });

export interface TableStat { name: string; rows: number }
export interface TableCount { table: string; old: number; new: number; skipped: number }
export interface MigrationReport {
  committed: boolean;
  counts: TableCount[];
  keyMismatch: string[];
  warnings: string[];
  detected: string[];
  samples: { staffNo: string; name: string; phone: string | null }[];
}
export interface About { version: string; exeSha256: string | null }

export const privacyStatus = () => c<number | null>('privacy_status');
export const privacyAccept = () => c<number>('privacy_accept');
export const piiAnonymize = (ids: number[]) => c<number>('pii_anonymize', { ids });
export const piiRetentionPreview = (activityId: number) => c<number>('pii_retention_preview', { activityId });
export const piiRetentionPurge = (activityId: number, days: number, confirm: string) =>
  c<number>('pii_retention_purge', { activityId, days, confirm });
export const dbStats = () => c<TableStat[]>('ops_db_stats');
export const dataBrowse = (table: string, page: number, size: number) =>
  c<Page<unknown[]>>('ops_data_browse', { table, page, size });
export interface LegacyOpts { saltB64?: string; iterations?: number }
export const migrateFromV1 = (dataBase64: string, passphrase: string | undefined, opts: LegacyOpts, commit: boolean) =>
  c<MigrationReport>('migrate_from_v1', { dataBase64, passphrase, opts, commit });
export const appAbout = () => call<About>('app_about', {});
