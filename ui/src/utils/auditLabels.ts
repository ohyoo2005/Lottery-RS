// 审计日志的中文呈现。库里与导出文件仍保存原始代码（便于核对哈希链与机器处理）。
import { CLAIM_LABEL } from '../api/ops';
import { PERMISSION_LABELS } from '../gen/constants';

export const ACTION_LABEL: Record<string, string> = {
  ACCOUNT_LOCKED: '账号锁定', ACTIVITY_ARCHIVE: '归档活动', ACTIVITY_CREATE: '新建活动', ACTIVITY_DELETE: '删除活动',
  ACTIVITY_POOL_COPY: '复制名单池', ACTIVITY_PRIZE_BIND: '绑定奖项', ACTIVITY_PRIZE_UNBIND: '解绑奖项',
  ACTIVITY_STATUS_CHANGE: '变更活动状态', ACTIVITY_UPDATE: '修改活动', ADMIN_VERIFY_FAILED: '管理员验证失败',
  AUDIT_EXPORT: '导出审计日志', AUDIT_VERIFY: '校验审计链', BACKUP_CREATE: '创建备份', BACKUP_PRUNE: '清理备份',
  BACKUP_RESTORE: '恢复备份', DATA_RESET: '数据重置', DICT_UPDATE: '修改字典', FAIRNESS_REPORT: '生成公平性报告',
  FAIRNESS_VERIFY: '复算验证', GAME_CLOSE: '结束抽奖品场次', GAME_OPEN: '开始抽奖品场次', GAME_TURN: '抽奖品上场抽取', GAME_VOID: '作废抽奖品场次', HELP_UPDATE: '修改使用说明', LOGIN: '登录', LOGIN_FAILED: '登录失败', LOGOUT: '退出登录',
  LOTTERY_DRAW: '抽奖', MEDIA_REMOVE: '移除大屏素材', MEDIA_UPDATE: '更新大屏素材', MIGRATION_RUN: '数据迁移',
  PARTICIPANT_CREATE: '新增人员', PARTICIPANT_DELETE: '删除人员', PARTICIPANT_EXPORT: '导出名单',
  PARTICIPANT_EXPORT_PLAIN: '导出明文手机号', PARTICIPANT_IMPORT: '导入名单', PARTICIPANT_PURGE: '彻底删除人员',
  PARTICIPANT_RESTORE: '恢复人员', PARTICIPANT_UPDATE: '修改人员', PASSWORD_CHANGE: '修改密码', PII_ANONYMIZE: '清除个人信息',
  PII_RETENTION_PURGE: '到期清除个人信息', PRIVACY_ACCEPT: '确认隐私声明', PRIZE_CREATE: '新增奖项', PRIZE_DELETE: '删除奖项',
  PRIZE_UPDATE: '修改奖项', RECORD_EXPORT: '导出中奖台账', ROLE_DELETE: '删除角色', ROLE_UPSERT: '保存角色',
  ROUND_CONFIRM: '确认轮次', ROUND_DELETE: '删除轮次', ROUND_FINISH: '收束轮次', ROUND_FREEZE: '冻结名单池',
  ROUND_REDRAW: '补抽', ROUND_START: '开始开奖', ROUND_UNFREEZE: '解除冻结', ROUND_UPSERT: '保存轮次', ROUND_VOID: '作废轮次',
  SENSITIVE_UPDATE: '修改敏感词', SETTING_UPDATE: '修改系统设置', STRATEGY_FIXED_SET: '设置内定', STRATEGY_UPDATE: '修改抽奖规则',
  USER_CREATE: '新建用户', USER_DELETE: '删除用户', USER_RESET_PWD: '重置密码', USER_UPDATE: '修改用户',
  WIN_CLAIM: '核销领奖', WIN_FORFEIT: '登记弃奖', WIN_VOID: '作废中奖',
};

export const TARGET_LABEL: Record<string, string> = {
  activity: '活动', activity_prize: '活动奖项', audit: '审计日志', backup: '备份', dict_item: '字典项', help_article: '使用说明',
  media: '大屏素材', participant: '人员', privacy: '隐私声明', prize: '奖项', role: '角色', round: '轮次',
  sensitive_word: '敏感词', setting: '系统设置', staff_prize_rule: '抽奖规则', system: '系统', user: '账号', win: '中奖记录',
};

export const DETAIL_LABEL: Record<string, string> = {
  activityId: '活动编号', added: '新增', all: '全部', baseRoundId: '原轮次编号', batch: '批次', bootstrap: '首次初始化',
  bootstrap_reissue: '重发初始密码', brokenAt: '断裂位置', bytes: '字节数', category: '分类', checked: '已校验', code: '编码',
  count: '数量', counts: '统计', deleted: '已删除', drawMode: '抽奖模式', drawn: '已抽出', dtype: '字典类型', enabled: '启用',
  encrypted: '加密', fixed: '内定', from: '原状态', icon: '图标', ids: '编号列表', inserted: '新增', invalid: '无效',
  kind: '类型', level: '等级', maskPhone: '手机号掩码', memberHash: '名单池指纹', mirror: '冗余副本', name: '名称', new: '新值',
  ok: '结果', old: '原值', operator: '经办人', participantId: '人员编号', permissionCount: '权限数', phoneChanged: '手机号变更',
  photo: '头像', plainPhone: '明文手机号', policy: '重复策略', poolAdded: '入池', poolRemoved: '出池', poolTotal: '名单池人数',
  prize: '奖项', prizeId: '奖项编号', protectBackupId: '保护性备份编号', pwdExpired: '密码过期', reason: '原因', records: '记录数',
  removed: '移除', removedRules: '移除规则数', revealed: '种子已公开', role: '角色', rows: '行数', ruleId: '规则编号',
  ruleType: '规则类型', schemaVersion: '库结构版本', scope: '范围', seedHash: '种子指纹', seqFrom: '起始序号', seqTo: '结束序号',
  size: '大小', skipped: '跳过', status: '状态', style: '样式', t: '类型', title: '标题', to: '新状态', totalQty: '名额',
  unclaimedOnly: '仅未领取', updated: '更新', username: '账号', window: '窗口',
};

const REASON: Record<string, string> = {
  unknown_user: '账号不存在', bad_password: '密码错误', locked: '账号已锁定', disabled: '账号已停用', not_admin: '不是管理员',
};
const ACT_STATUS = ['草稿', '进行中', '已暂停', '已结束', '已归档'];
const SCOPE: Record<string, string> = { business: '仅业务数据', all: '全部' };
const WINDOW: Record<string, string> = { admin: '管理端', display: '大屏' };
const RULE: Record<number, string> = { 1: '内定', 2: '禁止中此奖' };
const MODE = ['姓名滚动', '大转盘', '九宫格', '老虎机'];
const POLICY = ['允许重复中奖', '本活动不重复', '同奖项不重复'];

export const actionLabel = (a: string) => ACTION_LABEL[a] ?? a;

export function targetLabel(kind: string, id: string): string {
  const name = TARGET_LABEL[kind] ?? kind;
  if (!id) return name;
  if (id === 'batch') return `${name}（批量）`;
  return /^\d+$/.test(id) ? `${name} #${id}` : `${name}（${id}）`;
}

function valueLabel(action: string, key: string, v: unknown): string {
  if (typeof v === 'boolean') return v ? '是' : '否';
  if (v === null || v === undefined || v === '') return '无';
  if (Array.isArray(v)) return v.map((x) => valueLabel(action, key, x)).join('、');
  if (typeof v === 'object') return `{${detailLabel(action, v)}}`;
  const s = String(v);
  if (key === 'reason') return REASON[s] ?? s;
  if (key === 'scope') return SCOPE[s] ?? s;
  if (key === 'window') return WINDOW[s] ?? s;
  if (key === 'ruleType') return RULE[Number(v)] ?? s;
  if (key === 'drawMode') return MODE[Number(v)] ?? s;
  if (key === 'policy') return POLICY[Number(v)] ?? s;
  if ((key === 'from' || key === 'to' || key === 'status') && action === 'ACTIVITY_STATUS_CHANGE') return ACT_STATUS[Number(v)] ?? s;
  if (key === 'status' && action.startsWith('WIN_')) return CLAIM_LABEL[Number(v)] ?? s;
  if (key === 'role' || key === 'code') return PERMISSION_LABELS[s as keyof typeof PERMISSION_LABELS] ?? s;
  return s;
}

/** 把审计明细对象转成“字段：值；…”的中文句子。 */
export function detailLabel(action: string, detail: unknown): string {
  if (typeof detail !== 'object' || detail === null) return detail == null ? '' : String(detail);
  return Object.entries(detail as Record<string, unknown>)
    .map(([k, v]) => `${DETAIL_LABEL[k] ?? k}：${valueLabel(action, k, v)}`)
    .join('；');
}
