import { expect, test, type Page } from '@playwright/test';
import { callsOf, displayState, emit, login, mockTauri, openMenu, setData, winners } from './mock';

/** 所有中奖卡片都在视口内。 */
async function allVisible(page: Page, n: number) {
  const vp = page.viewportSize()!;
  for (const i of [1, n]) {
    const box = await page.getByText(`员工${i}`, { exact: true }).boundingBox();
    expect(box).not.toBeNull();
    expect(box!.x).toBeGreaterThanOrEqual(0);
    expect(box!.y).toBeGreaterThanOrEqual(0);
    expect(box!.x + box!.width).toBeLessThanOrEqual(vp.width);
    expect(box!.y + box!.height).toBeLessThanOrEqual(vp.height);
  }
}

for (const [w, h] of [[1920, 1080], [1366, 768], [1024, 768], [2560, 1080]] as const) {
  test(`大屏在 ${w}×${h} 下铺满且 100 人不溢出（问题一）`, async ({ page }) => {
    await page.setViewportSize({ width: w, height: h });
    await mockTauri(page);
    await page.goto('/#/display');
    await page.getByText('等待管理端推送数据…').waitFor();
    await emit(page, 'display://cfg', displayState());
    const stage = page.getByTestId('stage');
    await expect(stage).toBeVisible();
    const box = (await stage.boundingBox())!;
    expect([box.width, box.height]).toEqual([w, h]);
    await emit(page, 'draw://winners', { winners: winners(100) });
    await expect(page.getByText('员工100', { exact: true })).toBeVisible();
    await allVisible(page, 100);
    await page.screenshot({ path: `test-results/shots/display-${w}x${h}.png` });
  });
}

test('开始开奖后进入现场模式全屏，Esc 退出', async ({ page }) => {
  await mockTauri(page, {
    round_list: [{ ...displayState().round, status: 1, statusLabel: '已冻结' }],
    round_draw: { winners: winners(3), quotaFull: false },
  });
  await login(page);
  await openMenu(page, '抽奖控制台');
  await page.getByRole('button', { name: '开始开奖', exact: true }).click();
  // 只有一块屏：先问操作员，不直接盖住操作界面
  await expect(page.getByRole('dialog')).toContainText('只检测到一块屏幕');
  await page.getByRole('button', { name: '在本屏放映' }).click();
  await expect(page.getByRole('button', { name: '退出现场模式（Esc）' })).toBeVisible();
  expect((await callsOf(page, 'window_fullscreen')).at(-1)).toEqual({ on: true });
  await page.screenshot({ path: 'test-results/shots/live.png' });
  await page.keyboard.press('Escape');
  await expect(page.getByRole('button', { name: '退出现场模式（Esc）' })).toHaveCount(0);
  expect((await callsOf(page, 'window_fullscreen')).at(-1)).toEqual({ on: false });
});

test('自定义背景图生效，声音可关闭', async ({ page }) => {
  const png = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==';
  await mockTauri(page, {
    stage_assets_get: { assets: [{ kind: 'stage_background', mime: 'image/png', dataBase64: png }], sfxEnabled: true, sfxTheme: 'drum', musicEnabled: false, volume: 50, spinSecs: 1, showDepartment: false, showRemaining: true, showRoundInfo: true },
  });
  await page.goto('/#/display');
    await page.getByText('等待管理端推送数据…').waitFor();
  await emit(page, 'display://cfg', displayState({ winners: winners(3) }));
  await expect(page.getByTestId('stage')).toHaveCSS('background-image', /data:image\/png/);
  await expect(page.getByText('研发部')).toHaveCount(0);
  await page.getByRole('button', { name: '关闭声音' }).click();
  await expect(page.getByRole('button', { name: '打开声音' })).toBeVisible();
});

test('引导条带着走完一整轮：新建→开始本轮→抽取→公布完毕', async ({ page }) => {
  const base = displayState().round;
  const at = (status: number, extra = {}) => [{ ...base, status, statusLabel: ['草稿', '已冻结', '开奖中', '待确认', '已完成'][status], ...extra }];
  await mockTauri(page, { round_list: [], round_upsert: 1, round_draw: { winners: winners(3), quotaFull: true } });
  await login(page);
  await openMenu(page, '抽奖控制台');
  const guide = page.getByTestId('draw-guide');
  // 只有一个活动时自动选中
  await expect(guide).toContainText('新建一个轮次');
  await expect(guide).toBeInViewport();
  await page.screenshot({ path: 'test-results/shots/draw-guide.png' });
  await guide.getByRole('button', { name: '新建轮次' }).click();
  await expect(page.getByRole('dialog').locator('input').first()).toHaveValue('一等奖抽奖');
  await setData(page, 'round_list', at(0));
  await page.getByRole('dialog').getByRole('button', { name: /确\s*定|OK/ }).click();
  await setData(page, 'round_list', at(2));
  await guide.getByRole('button', { name: '开始本轮' }).click();
  await page.getByRole('button', { name: '在本屏放映' }).click();
  await expect(page.getByRole('button', { name: '退出现场模式（Esc）' })).toBeVisible();
  await page.keyboard.press('Escape');
  await setData(page, 'round_list', at(2, { drawnCount: 3, remainingQty: 0 }));
  await guide.getByRole('button', { name: /抽取一批/ }).click();
  await setData(page, 'activity_get', { id: 1, name: '2027 新春年会', status: 1, drawMode: 0, memberCount: 8, prizes: [{ apId: 1, prizeId: 1, prizeName: '一等奖', totalQty: 3, drawnQty: 3, remainingQty: 0, redrawQty: 0, unlockHint: '' }] });
  await guide.getByRole('button', { name: '公布完毕' }).click();
  await setData(page, 'round_list', at(4, { drawnCount: 3, remainingQty: 0 }));
  await page.getByRole('button', { name: '确认公布' }).click();
  await expect(guide).toContainText('所有名额都已抽完');
  for (const cmd of ['round_upsert', 'round_freeze', 'round_start', 'round_draw', 'round_finish', 'round_confirm']) {
    expect((await callsOf(page, cmd)).length, cmd).toBe(1);
  }
});

test('使用说明左右两栏都是白底卡片；数据库自愈后弹窗确认', async ({ page }) => {
  await mockTauri(page, { sys_recover_note: { quarantined: 'lottery.db.corrupt', restoredFrom: '', backupCreatedAt: 0 } });
  await login(page);
  await expect(page.getByText('数据库曾损坏，请先核对数据')).toBeVisible();
  await page.screenshot({ path: 'test-results/shots/recovered.png' });
  await page.getByRole('button', { name: '我已知晓' }).click();
  await openMenu(page, '使用说明');
  const cards = page.locator('.ant-layout-content .ant-card');
  await expect(cards).toHaveCount(2);
  const bg = await cards.evaluateAll((els) => els.map((e) => getComputedStyle(e).backgroundColor));
  expect(bg[0]).toBe(bg[1]);
  await page.screenshot({ path: 'test-results/shots/help.png' });
});

test('公平性报告在抽奖回看里导出，中奖核验不重复放', async ({ page }) => {
  await mockTauri(page, { fairness_report: { dataBase64: 'PGh0bWw+', mime: 'text/html' }, save_file: true });
  await login(page);
  await openMenu(page, '抽奖回看');
  await page.locator('.ant-layout-content .ant-select').first().click();
  await page.getByTitle('2027 新春年会').click();
  await page.getByRole('button', { name: '导出公平性报告' }).click();
  await expect.poll(async () => (await callsOf(page, 'fairness_report')).length).toBe(1);
  await openMenu(page, '中奖核验');
  await expect(page.getByRole('button', { name: '导出台账' })).toBeVisible();
  await expect(page.getByRole('button', { name: '导出公平性报告' })).toHaveCount(0);
});

test('大转盘：待开奖时显示，开奖时转动，之后公布名单；轮次信息可隐藏', async ({ page }) => {
  await mockTauri(page);
  await page.goto('/#/display');
  await page.getByText('等待管理端推送数据…').waitFor();
  const one = { ...displayState().round, batchSize: 1 };
  await emit(page, 'display://cfg', displayState({ drawMode: 1, round: one, candidates: ['员工2', '员工3', '员工4', '员工5', '员工6'] }));
  await expect(page.getByTestId('wheel')).toBeVisible();
  await page.screenshot({ path: 'test-results/shots/wheel-idle.png' });
  await setData(page, 'stage_assets_get', { assets: [], sfxEnabled: false, sfxTheme: 'classic', musicEnabled: false, volume: 0, spinSecs: 3, showDepartment: true, showRemaining: true, showRoundInfo: false });
  await emit(page, 'display://assets');
  await expect(page.getByTestId('round-info')).toHaveCount(0);
  await emit(page, 'draw://winners', { winners: winners(1) });
  await expect(page.getByTestId('wheel')).toHaveAttribute('data-spinning', 'true');
  await page.waitForTimeout(900);
  await page.screenshot({ path: 'test-results/shots/wheel-spin.png' });
  await expect(page.getByText('员工1', { exact: true })).toBeVisible();
});

test('控制台：隐藏预览与名额开关、收起菜单；画面已显示名额时抽满不弹提示', async ({ page }) => {
  await mockTauri(page, {
    round_list: [{ ...displayState().round, status: 2, statusLabel: '开奖中' }],
    display_state_get: displayState({ drawMode: 1 }),
    round_draw: { winners: winners(3), quotaFull: true },
  });
  await login(page);
  await openMenu(page, '抽奖控制台');
  await expect(page.getByTestId('stage')).toBeInViewport();
  await page.screenshot({ path: 'test-results/shots/console.png' });
  await page.getByTestId('draw-guide').getByRole('button', { name: /抽取一批/ }).click();
  await expect.poll(async () => (await callsOf(page, 'round_draw')).length).toBe(1);
  await expect(page.getByText('名额已抽满，可以“收束本轮”。')).toHaveCount(0);
  await page.getByRole('switch', { name: '大屏显示已抽与剩余名额' }).click();
  expect((await callsOf(page, 'stage_view_set')).at(-1)).toMatchObject({ showRoundInfo: true, showRemaining: false });
  await page.getByRole('button', { name: '隐藏预览' }).click();
  await expect(page.getByTestId('stage')).toHaveCount(0);
  // 预览收起后仍能继续抽取下一批
  await expect(page.getByTestId('draw-guide').getByRole('button', { name: /抽取一批/ })).toBeEnabled();
  await page.getByTestId('draw-guide').getByRole('button', { name: /抽取一批/ }).click();
  await expect.poll(async () => (await callsOf(page, 'round_draw')).length).toBe(2);
  await page.getByRole('button', { name: '收起菜单' }).click();
  await expect(page.getByRole('menuitem', { name: /审计日志/ })).toBeHidden();
  await page.screenshot({ path: 'test-results/shots/collapsed.png' });
});

test('现场模式：操作条自动隐藏，空格抽取', async ({ page }) => {
  await mockTauri(page, {
    round_list: [{ ...displayState().round, status: 2, statusLabel: '开奖中' }],
    display_state_get: displayState({ drawMode: 1 }),
    round_draw: { winners: winners(1), quotaFull: false },
  });
  await login(page);
  await openMenu(page, '抽奖控制台');
  await page.getByRole('button', { name: '本屏全屏放映' }).click();
  const bar = page.getByTestId('live-controls');
  await expect(bar).toHaveCSS('opacity', '1');
  await page.screenshot({ path: 'test-results/shots/live-controls.png' });
  await expect(bar).toHaveCSS('opacity', '0', { timeout: 6000 });
  await page.screenshot({ path: 'test-results/shots/live-wheel.png' });
  await page.keyboard.press('Space');
  await expect.poll(async () => (await callsOf(page, 'round_draw')).length).toBe(1);
});

test('向导：必填步骤没完成时不能往后跳', async ({ page }) => {
  await mockTauri(page, { participant_page: { total: 0, page: 1, size: 20, items: [] } });
  await login(page);
  await openMenu(page, '抽奖配置');
  await page.getByRole('button', { name: '下一步' }).click();
  await expect(page.getByText('请先新增或导入至少一名人员。')).toBeVisible();
  await expect(page.getByText('第 1 步：导入名单')).toBeVisible();
});

const board = (turns: unknown[], left = [1, 3], status = 2) => ({
  id: 9, name: '幸运大转盘', status, seedHash: 'c'.repeat(64),
  segments: [{ apId: 1, label: '一等奖', left: left[0] }, { apId: null, label: '谢谢参与', left: left[1] }], turns,
});
const turn = (seq: number, apId: number | null) => ({ seq, name: `员工${seq}`, department: '研发部', apId, prizeName: apId ? '一等奖' : null });

for (const [mode, id, file] of [[1, 'wheel', 'game-wheel'], [2, 'prize-grid', 'game-grid'], [3, 'prize-reels', 'game-reels']] as const) {
  test(`抽奖品盘面（模式 ${mode}）：表演后公布结果，空签如实说明`, async ({ page }) => {
    await mockTauri(page);
    await page.goto('/#/display');
    await page.getByText('等待管理端推送数据…').waitFor();
    await emit(page, 'display://cfg', displayState({ drawMode: mode, round: null, game: board([]) }));
    await expect(page.getByTestId('game-legend')).toContainText('谢谢参与 3');
    await emit(page, 'display://cfg', displayState({ drawMode: mode, round: null, game: board([turn(1, null)], [1, 2]) }));
    await expect(page.getByTestId(id)).toBeVisible();
    // 表演中仍按抽取前的数量展示
    await expect(page.getByTestId('game-legend')).toContainText('谢谢参与 3');
    await page.waitForTimeout(350);
    await page.screenshot({ path: `test-results/shots/${file}.png` });
    await expect(page.getByTestId('game-result')).toContainText('很遗憾，本次没有中奖', { timeout: 8000 });
    await page.screenshot({ path: `test-results/shots/${file}-result.png` });
  });
}

test('大屏：作废说明、本轮累计名单、全场榜单', async ({ page }) => {
  await mockTauri(page);
  await page.goto('/#/display');
  await page.getByText('等待管理端推送数据…').waitFor();
  const r = { ...displayState().round, batchSize: 2 };
  await emit(page, 'display://cfg', displayState({ round: r, winners: winners(6) }));
  await expect(page.getByTestId('earlier-winners')).toContainText('员工1、员工2、员工3、员工4');
  await expect(page.getByText(/公平公示码 aaaaaaaa/)).toBeVisible();
  await expect(page.getByTestId('round-info')).not.toContainText('开奖中');
  await page.screenshot({ path: 'test-results/shots/cumulative.png' });
  await emit(page, 'display://board', [{ prizeName: '一等奖', winners: [{ name: '张三', department: '研发部', staffNo: null }] }, { prizeName: '二等奖', winners: Array.from({ length: 30 }, (_, i) => ({ name: `员工${i + 1}`, department: '市场部', staffNo: null })) }]);
  await expect(page.getByTestId('honor-board')).toContainText('中奖榜单（1 / 2）');
  await page.screenshot({ path: 'test-results/shots/honor.png' });
  await emit(page, 'display://board', null);
  await emit(page, 'display://cfg', displayState({ round: { ...r, status: 5 }, winners: [] }));
  await expect(page.getByText('本轮结果已作废，将重新抽取')).toBeVisible();
});

const game = (turns: unknown[] = []) => ({
  id: 9, activityId: 1, name: '幸运抽奖', status: 2, blankCount: 4, blankLeft: 4, ticketsLeft: 7, allowWinners: false, seedHash: 'c'.repeat(64),
  items: [{ apId: 1, roundId: 3, prizeName: '一等奖', qty: 3, left: 3 }], turns,
});

test('抽奖品：开场说明规则→选人抽奖→结束本场', async ({ page }) => {
  await mockTauri(page, {
    round_list: [], game_open: 9, display_monitors: 2,
    game_candidates: [{ id: 1, staffNo: 'E001', name: '员工1', department: '研发部' }],
  });
  await login(page);
  await openMenu(page, '抽奖控制台');
  await page.getByRole('button', { name: '开始“抽奖品”' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('空签数量').fill('4');
  await expect(dialog).toContainText('共 7 张签，其中有奖 3 张');
  await page.screenshot({ path: 'test-results/shots/game-open.png' });
  await setData(page, 'game_latest', game());
  await dialog.getByRole('button', { name: '开始本场' }).click();
  // 检测到第二块屏幕：直接在那块屏幕打开大屏
  await expect.poll(async () => (await callsOf(page, 'window_open')).length).toBe(1);
  expect((await callsOf(page, 'game_open'))[0]).toMatchObject({ req: { apIds: [1], blankCount: 4, allowWinners: false } });
  const panel = page.getByTestId('game-panel');
  await panel.getByRole('combobox').click();
  await page.getByTitle(/员工1（E001/).click();
  await panel.getByRole('button', { name: '让他抽奖' }).click();
  await expect.poll(async () => (await callsOf(page, 'game_turn')).length).toBe(1);
  await page.screenshot({ path: 'test-results/shots/game-console.png', fullPage: true });
  await panel.getByRole('button', { name: '结束本场' }).click();
  await page.getByRole('dialog').getByRole('button', { name: '结束本场' }).click();
  await expect.poll(async () => (await callsOf(page, 'game_close')).length).toBe(1);
});

test('已建过轮次的奖项不能再建；全部建过时按钮停用', async ({ page }) => {
  await mockTauri(page);
  await login(page);
  await openMenu(page, '抽奖控制台');
  await expect(page.getByRole('button', { name: '新建轮次' })).toBeDisabled();
  await expect(page.getByRole('button', { name: '开始“抽奖品”' })).toBeDisabled();
  await page.getByRole('button', { name: '大屏显示中奖榜单' }).click();
  await expect(page.getByRole('button', { name: '收起中奖榜单' })).toBeVisible();
});
