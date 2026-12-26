// M2 筹备类命令的类型化封装（对应 crates/ipc/src/prep_cmds.rs）。
// 令牌每次调用显式传入；二进制（xlsx / 图片）一律 base64 字符串。
import { call } from './client';
import { getToken } from './session';

const t = () => getToken() ?? '';
const c = <T>(cmd: string, args: Record<string, unknown> = {}) => call<T>(cmd, { token: t(), ...args });

export interface Page<T> {
  total: number;
  page: number;
  size: number;
  items: T[];
}
export interface FileDto {
  mime: string;
  dataBase64: string;
}
export interface ImageDto {
  mime: string;
  dataBase64: string;
}

// ───── 名单 ─────
export interface Participant {
  id: number;
  staffNo: string;
  name: string;
  department: string;
  ptype: number;
  phoneMask: string | null;
  hasPhoto: boolean;
  weight: number;
  tags: string[];
  status: number; // 0 正常 / 1 禁抽 / 2 已删除
  sortOrder: number;
  updatedAt: number;
}
export interface ParticipantFilter {
  keyword?: string;
  department?: string;
  ptype?: number;
  status?: number;
}
export interface ParticipantInput {
  id?: number;
  staffNo: string;
  name: string;
  department: string;
  ptype: number;
  /** undefined 保持不变；空串清空；号码则重新加密保存。 */
  phone?: string;
  weight: number;
  tags: string[];
  status: number;
}
export interface ImportOptions {
  dedupe: boolean;
  updateOnConflict: boolean;
}
export interface ImportReport {
  inserted: number;
  updated: number;
  skipped: number;
  errorCount: number;
  errorRows: { line: number; staffNo: string; name: string; reason: string }[];
  errFile: string | null;
}

export const participantPage = (filter: ParticipantFilter, page: number, size: number) =>
  c<Page<Participant>>('participant_page', { filter, page, size });
export const participantUpsert = (req: ParticipantInput) => c<number>('participant_upsert', { req });
export const participantSoftDelete = (ids: number[]) => c<number>('participant_soft_delete', { ids });
export const participantRestore = (ids: number[]) => c<number>('participant_restore', { ids });
export const participantPurge = (ids: number[], confirmText: string, reason: string) =>
  c<number>('participant_purge', { ids, confirmText, reason });
export const participantImport = (dataBase64: string, options: ImportOptions) =>
  c<ImportReport>('participant_import', { dataBase64, options });
export const participantExport = (filter: ParticipantFilter, maskPhone: boolean, plainPhone: boolean) =>
  c<FileDto>('participant_export', { filter, maskPhone, plainPhone });
export const participantTemplate = () => c<FileDto>('participant_template');
export const participantPhotoSet = (id: number, dataBase64: string) =>
  c<null>('participant_photo_set', { id, dataBase64 });
export const participantPhotoGet = (id: number) => c<ImageDto | null>('participant_photo_get', { id });

// ───── 奖项 ─────
export interface Prize {
  id: number;
  name: string;
  level: number;
  hasIcon: boolean;
  remark: string;
  isEnabled: boolean;
  boundActivities: number;
  updatedAt: number;
}
export interface PrizeInput {
  id?: number;
  name: string;
  level: number;
  remark: string;
  isEnabled: boolean;
}
export const prizePage = (keyword: string | undefined, enabled: boolean | undefined, page: number, size: number) =>
  c<Page<Prize>>('prize_page', { keyword, enabled, page, size });
export const prizeUpsert = (req: PrizeInput) => c<number>('prize_upsert', { req });
export const prizeDelete = (id: number) => c<null>('prize_delete', { id });
export const prizeIconSet = (id: number, dataBase64: string) => c<null>('prize_icon_set', { id, dataBase64 });
export const prizeIconGet = (id: number) => c<ImageDto | null>('prize_icon_get', { id });

// ───── 活动 ─────
export interface Activity {
  id: number;
  name: string;
  description: string;
  drawMode: number;
  status: number;
  planStart: number | null;
  planEnd: number | null;
  createdBy: string;
  createdAt: number;
  updatedAt: number;
  prizeCount: number;
  memberCount: number;
}
export interface ActivityPrize {
  apId: number;
  prizeId: number;
  prizeName: string;
  prizeLevel: number;
  totalQty: number;
  drawnQty: number;
  remainingQty: number;
  /** 弃奖空出、可补抽的名额。 */
  redrawQty?: number;
  sortOrder: number;
}
export type ActivityDetail = Activity & { prizes: ActivityPrize[] };
export interface ActivityInput {
  id?: number;
  name: string;
  description: string;
  drawMode: number;
  planStart?: number | null;
  planEnd?: number | null;
}
export interface PoolMember {
  id: number;
  staffNo: string;
  name: string;
  department: string;
  status: number;
  weight: number;
}
export type StatusAction = 'activate' | 'pause' | 'complete' | 'archive';

export const ACTIVITY_STATUS = ['草稿', '进行中', '已暂停', '已结束', '已归档'];

export const activityPage = (status: number | undefined, keyword: string | undefined, page: number, size: number) =>
  c<Page<Activity>>('activity_page', { status, keyword, page, size });
export const activityGet = (id: number) => c<ActivityDetail>('activity_get', { id });
export const activityUpsert = (req: ActivityInput) => c<number>('activity_upsert', { req });
export const activityDelete = (id: number, confirmText: string) => c<null>('activity_delete', { id, confirmText });
export const activitySetStatus = (id: number, action: StatusAction) =>
  c<{ status: number; poolEmpty: boolean }>('activity_set_status', { id, action });
export const activityPrizeBind = (activityId: number, prizeId: number, totalQty: number) =>
  c<number>('activity_prize_bind', { req: { activityId, prizeId, totalQty } });
export const activityPrizeUpdate = (apId: number, totalQty: number) =>
  c<null>('activity_prize_update', { apId, totalQty });
export const activityPrizeSort = (activityId: number, apIds: number[]) =>
  c<null>('activity_prize_sort', { activityId, apIds });
export const participantSort = (ids: number[]) => c<null>('participant_sort', { ids });
export const activityPoolAddType = (activityId: number, ptype: number) =>
  c<number>('activity_pool_add_type', { activityId, ptype });
export const activityPrizeUnbind = (apId: number) => c<null>('activity_prize_unbind', { apId });
/** participantIds 省略 = 加入名单库内全部未删除人员。 */
export const activityPoolAdd = (activityId: number, participantIds?: number[]) =>
  c<number>('activity_pool_add', { activityId, participantIds: participantIds ?? null });
export const activityPoolRemove = (activityId: number, participantIds: number[]) =>
  c<number>('activity_pool_remove', { activityId, participantIds });
export const activityPoolPage = (activityId: number, keyword: string | undefined, page: number, size: number) =>
  c<Page<PoolMember>>('activity_pool_page', { activityId, keyword, page, size });
export const activityPoolCopy = (fromActivityId: number, toActivityId: number) =>
  c<number>('activity_pool_copy', { fromActivityId, toActivityId });

// ───── 策略 ─────
export interface Rule {
  id: number;
  activityId: number | null;
  prizeId: number;
  prizeName: string;
  participantId: number;
  staffNo: string;
  name: string;
  ruleType: number; // 1 内定 / 2 禁止中此奖
  reason: string;
  createdBy: string;
  createdAt: number;
}
export const ruleSet = (activityId: number, prizeId: number, participantIds: number[], ruleType: number, reason: string) =>
  c<number[]>('prize_rule_set', { req: { activityId, prizeId, participantIds, ruleType, reason } });
export const ruleRemove = (ruleType: number, ids: number[], reason: string) =>
  c<number>('prize_rule_remove', { ruleType, ids, reason });
export const ruleList = (activityId: number | undefined, ruleType?: number) =>
  c<Rule[]>('prize_rule_list', { activityId, ruleType });

// ───── 设置 / 字典 / 敏感词 / 帮助 ─────
export type SettingValue = string | number | boolean;
export const settingGet = (scope?: string) => c<Record<string, SettingValue>>('setting_get', { scope });
export const settingSet = (key: string, value: SettingValue) => c<SettingValue>('setting_set', { key, value });

export interface DictItem {
  id?: number;
  dtype: string;
  code: string;
  name: string;
  sortOrder: number;
  isEnabled: boolean;
}
export const dictList = (dtype?: string) => c<DictItem[]>('dict_list', { dtype });
export const dictUpsert = (item: DictItem) => c<number>('dict_upsert', { item });
export const dictDelete = (id: number) => c<null>('dict_delete', { id });

export interface SensitiveWord {
  id?: number;
  word: string;
  category: number;
  isEnabled: boolean;
}
export const swPage = (keyword: string | undefined, category: number | undefined, page: number, size: number) =>
  c<Page<SensitiveWord>>('sw_page', { keyword, category, page, size });
export const swUpsert = (item: SensitiveWord) => c<number>('sw_upsert', { item });
export const swDelete = (id: number) => c<null>('sw_delete', { id });
export const swImport = (text: string, category: number) =>
  c<{ inserted: number; skipped: number; invalid: number }>('sw_import', { text, category });

export interface HelpArticle {
  id?: number;
  category: string;
  title: string;
  content: string;
  sortOrder: number;
  updatedAt?: number;
}
export const helpPage = (category?: string, keyword?: string) => c<HelpArticle[]>('help_page', { category, keyword });
export const helpUpsert = (article: HelpArticle) => c<number>('help_upsert', { article });
export const helpDelete = (id: number) => c<null>('help_delete', { id });

export interface StyleCfg {
  preset?: string;
  background?: string;
  textColor?: string;
  accent?: string;
  title?: string;
  showSeedHash?: boolean;
}
export const activityStyleGet = (id: number) => c<StyleCfg>('activity_style_get', { id });
export const activityStyleSet = (id: number, style: StyleCfg) => c<null>('activity_style_set', { id, style });
