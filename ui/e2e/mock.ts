import type { Page } from '@playwright/test';
import { PERMISSIONS } from '../src/gen/constants';

export type Overrides = Record<string, unknown>;

const round = (status: number, extra: Record<string, unknown> = {}) => ({
  id: 1, activityId: 1, apId: 1, name: '第一轮', kind: 0, parentRoundId: null, status,
  statusLabel: ['草稿', '已冻结', '开奖中', '待确认', '已完成', '已作废'][status], repeatPolicy: 1, batchSize: 3,
  drawnCount: 0, remainingQty: 3, prizeName: '一等奖', poolTotal: status > 0 ? 8 : null,
  seedHash: status > 0 ? 'a'.repeat(64) : null, memberHash: status > 0 ? 'b'.repeat(64) : null, algoVer: 'v1', voidReason: null, ...extra,
});

export const winners = (n: number) => Array.from({ length: n }, (_, i) => ({
  id: i + 1, seq: i + 1, staffNo: `E${String(i + 1).padStart(3, '0')}`, name: `员工${i + 1}`, department: '研发部',
}));

export const displayState = (extra: Record<string, unknown> = {}) => ({
  activityId: 1, activityName: '2027 新春年会', drawMode: 0, style: {}, round: round(2), winners: [], ...extra,
});

const pageOf = (items: unknown[], size = 20) => ({ total: items.length, page: 1, size, items });
const activity = { id: 1, name: '2027 新春年会', description: '', drawMode: 0, status: 1, planStart: null, planEnd: null, prizeCount: 1, memberCount: 8 };

export const FIXTURES: Overrides = {
  app_boot_info: { needRecovery: false, keyringDegraded: false, firstRun: null },
  auth_login: { token: 't', permissions: [...PERMISSIONS], user: { id: 1, username: 'admin', displayName: '超级管理员', roleCode: 'admin', mustChangePwd: false } },
  privacy_status: 1,
  sys_alerts: [],
  setting_get: {},
  stage_assets_get: { assets: [], sfxEnabled: true, sfxTheme: 'classic', musicEnabled: false, volume: 0, spinSecs: 1, showDepartment: true, showRemaining: true, showRoundInfo: true },
  sys_health: [{ key: 'db', label: '数据库完整性', level: 'ok', detail: '通过' }],
  record_stats: { total: 0, claimed: 0, pending: 0, forfeited: 0, voided: 0, claimRate: 0 },
  participant_page: pageOf([{ id: 1, staffNo: 'E001', name: '员工1', department: '研发部', ptype: 0, phoneMask: '138****5678', weight: 1, tags: [], status: 0, hasPhoto: false }]),
  participant_upsert: 2,
  activity_pool_add: 1,
  activity_pool_page: pageOf([]),
  prize_rule_list: [],
  draw_event_list: [],
  round_winners: [],
  dict_list: [{ id: 1, dtype: 'ptype', code: '0', name: '内部', sortOrder: 0, isEnabled: true }],
  prize_page: pageOf([{ id: 1, name: '一等奖', level: 1, remark: '', isEnabled: true, hasIcon: false, boundActivities: 1 }]),
  activity_page: pageOf([activity]),
  activity_get: { ...activity, prizes: [{ apId: 1, prizeId: 1, prizeName: '一等奖', totalQty: 3, drawnQty: 0, remainingQty: 3, unlockHint: '' }] },
  round_list: [round(1)],
  round_unfinished: [],
  display_state_get: displayState({ round: round(1) }),
  display_present: false,
  display_monitors: 1,
  game_latest: null,
  honor_roll: [],
  window_is_fullscreen: false,
  audit_actions: ['LOGIN_FAILED', 'ROUND_VOID'],
  audit_page: pageOf([
    { seq: 2, ts: 0, username: 'admin', action: 'LOGIN_FAILED', targetKind: 'user', targetId: '1', detail: { reason: 'bad_password' }, hash: 'x' },
    { seq: 1, ts: 0, username: 'admin', action: 'ROUND_VOID', targetKind: 'round', targetId: '3', detail: { reason: '现场重抽' }, hash: 'y' },
  ]),
  sys_info: { version: '0.2.1', schemaVersion: 5, dbBytes: 4096, freeBytes: 1e9, auditCount: 2, keyringDegraded: false },
  sys_recover_note: null,
  backup_list: [],
  ops_db_stats: [],
  history_activities: [activity],
  activity_style_get: {},
  app_about: { version: '0.2.1', exeSha256: null },
  data_reset: 1,
  help_page: [{ id: 1, category: '入门', title: '快速开始', content: '<p>第一步</p>', sortOrder: 0 }],
  sw_page: pageOf([]),
  record_page: pageOf([]),
  user_list: [],
  role_list: [],
};

/** 在页面脚本之前装好假的 Tauri IPC；记录全部调用供断言。`fail` 里的命令返回错误包络或直接拒绝。 */
export async function mockTauri(page: Page, overrides: Overrides = {}, fail: Record<string, { code: string; msg: string } | 'reject'> = {}) {
  await page.addInitScript(({ data, failures }) => {
    const w = window as unknown as Record<string, unknown>;
    const calls: { cmd: string; args: unknown }[] = [];
    const callbacks = new Map<number, (e: unknown) => void>();
    const listeners: { id: number; event: string; handler: number }[] = [];
    let next = 1;
    w.__calls = calls;
    w.__data = data;
    w.__emit = (event: string, payload: unknown) => listeners
      .filter((l) => l.event === event)
      .forEach((l) => callbacks.get(l.handler)?.({ event, id: l.id, payload }));
    w.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: () => undefined };
    w.__TAURI_INTERNALS__ = {
      transformCallback: (cb: (e: unknown) => void) => { const id = next++; callbacks.set(id, cb); return id; },
      unregisterCallback: (id: number) => callbacks.delete(id),
      invoke: async (cmd: string, args: Record<string, unknown>) => {
        if (cmd === 'plugin:event|listen') {
          const id = next++;
          listeners.push({ id, event: String(args.event), handler: Number(args.handler) });
          return id;
        }
        if (cmd === 'plugin:event|unlisten') {
          const i = listeners.findIndex((l) => l.id === args.eventId);
          if (i >= 0) listeners.splice(i, 1);
          return null;
        }
        calls.push({ cmd, args });
        const f = failures[cmd];
        if (f === 'reject') throw new Error('command crashed');
        if (f) return { ok: false, code: f.code, msg: f.msg, detail: null };
        if (cmd in data) return { ok: true, data: data[cmd] };
        if (cmd.endsWith('_page')) return { ok: true, data: { total: 0, page: 1, size: 20, items: [] } };
        return { ok: true, data: cmd.endsWith('_list') ? [] : null };
      },
    };
  }, { data: { ...FIXTURES, ...overrides }, failures: fail });
}

export const callsOf = (page: Page, cmd: string) => page.evaluate(
  (c) => (window as unknown as { __calls: { cmd: string; args: Record<string, unknown> }[] }).__calls.filter((x) => x.cmd === c).map((x) => x.args),
  cmd,
);
export const emit = (page: Page, event: string, payload: unknown = null) => page.evaluate(
  ([e, p]) => (window as unknown as { __emit: (e: string, p: unknown) => void }).__emit(e as string, p),
  [event, payload] as const,
);

/** 运行中改写某个命令的返回值，用来模拟状态推进。 */
export const setData = (page: Page, cmd: string, value: unknown) => page.evaluate(
  ([c, v]) => { (window as unknown as { __data: Record<string, unknown> }).__data[c as string] = v; },
  [cmd, value] as const,
);

export async function login(page: Page) {
  await page.goto('/');
  await page.getByLabel('用户名').fill('admin');
  await page.getByLabel('密码').fill('Passw0rd123');
  await page.getByRole('button', { name: /登\s*录/ }).click();
  await page.getByRole('menuitem', { name: /首页/ }).waitFor();
}
export const openMenu = (page: Page, name: string) => page.getByRole('menuitem', { name: new RegExp(name) }).click();
