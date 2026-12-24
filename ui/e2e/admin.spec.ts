import { expect, test, type Page } from '@playwright/test';
import { callsOf, emit, login, mockTauri, openMenu } from './mock';

const pageErrors: string[] = [];
test.beforeEach(({ page }) => {
  pageErrors.length = 0;
  page.on('pageerror', (e) => pageErrors.push(e.message));
});
test.afterEach(() => expect(pageErrors).toEqual([]));

const shot = (page: Page, name: string) => page.screenshot({ path: `test-results/shots/${name}.png` });

test('全部菜单带图标且都能打开，没有脚本错误（问题三、四）', async ({ page }) => {
  await mockTauri(page);
  await login(page);
  const items = page.getByRole('menuitem');
  const count = await items.count();
  expect(count).toBe(17);
  for (let i = 0; i < count; i += 1) {
    await expect(items.nth(i).locator('.anticon')).toBeVisible();
    await items.nth(i).click();
    await page.waitForTimeout(150);
    await expect(page.getByText('这个页面暂时出了点问题')).toHaveCount(0);
    await expect(page.getByText('is not valid JSON')).toHaveCount(0);
  }
  await openMenu(page, '奖项管理');
  await expect(page.getByRole('cell', { name: '一等奖' })).toBeVisible();
  await openMenu(page, '活动管理');
  await expect(page.getByText('2027 新春年会')).toBeVisible();
});

test('首页：健康状态定时刷新并显示更新时间，可进入向导（问题七、八）', async ({ page }) => {
  await page.clock.install();
  await mockTauri(page);
  await login(page);
  await expect(page.getByText(/每 30 秒自动检查 · 更新于/)).toBeVisible();
  const before = (await callsOf(page, 'sys_health')).length;
  await page.clock.fastForward(31_000);
  await expect.poll(async () => (await callsOf(page, 'sys_health')).length).toBeGreaterThan(before);
  await shot(page, 'home');
  await page.getByRole('button', { name: '开始抽奖配置' }).click();
  await expect(page.getByText('第 1 步：导入名单')).toBeVisible();
});

test('向导八步在一页内走完', async ({ page }) => {
  await mockTauri(page);
  await login(page);
  await openMenu(page, '抽奖配置');
  for (let i = 0; i < 2; i += 1) await page.getByRole('button', { name: '下一步' }).click();
  await page.locator('.ant-card .ant-select').first().click();
  await page.getByTitle('2027 新春年会').click();
  await shot(page, 'wizard-activity');
  for (const title of ['第 4 步：奖项名额', '第 5 步：名单池', '第 6 步：中奖规则', '第 7 步：大屏与声音', '第 8 步：开始抽奖']) {
    await page.getByRole('button', { name: '下一步' }).click();
    await expect(page.getByText(title)).toBeVisible();
  }
  await expect(page.getByRole('button', { name: '现场模式（全屏）' })).toBeVisible();
  await expect(page.getByTestId('draw-guide')).toContainText('“第一轮”名单池已冻结');
  await shot(page, 'wizard-draw');
});

test('新增人员：手机号与工号有类型、长度和格式限制（问题十）', async ({ page }) => {
  await mockTauri(page);
  await login(page);
  await openMenu(page, '名单管理');
  await page.getByRole('button', { name: '新增人员' }).click();
  const dialog = page.getByRole('dialog');
  const phone = dialog.getByLabel('手机号');
  await phone.pressSequentially("abc' OR 1=1;--");
  await expect(phone).toHaveValue('11');
  await dialog.getByLabel('工号').pressSequentially('E9;DROP <x>');
  await expect(dialog.getByLabel('工号')).toHaveValue('E9DROPx');
  await dialog.getByLabel('姓名').pressSequentially('张三<script>');
  await expect(dialog.getByLabel('姓名')).toHaveValue('张三script');
  await dialog.getByRole('button', { name: /保\s*存/ }).click();
  await expect(dialog.getByText('请输入 1 开头的 11 位大陆手机号')).toBeVisible();
  expect(await callsOf(page, 'participant_upsert')).toHaveLength(0);
  await shot(page, 'participant-validation');
  await phone.fill('13812345678901');
  await expect(phone).toHaveValue('13812345678');
  await dialog.getByRole('button', { name: /保\s*存/ }).click();
  await expect.poll(async () => (await callsOf(page, 'participant_upsert')).length).toBe(1);
});

test('现场登记成功后有提示（问题十一）', async ({ page }) => {
  await mockTauri(page);
  await login(page);
  await openMenu(page, '现场登记');
  await page.getByLabel(/工号/).fill('E100');
  await page.getByLabel('姓名').fill('李四');
  await page.getByRole('button', { name: /登记/ }).click();
  await expect(page.getByText('添加成功，可在“名单管理”中查看。')).toBeVisible();
});

test('审计日志显示中文（问题五）', async ({ page }) => {
  await mockTauri(page);
  await login(page);
  await openMenu(page, '审计日志');
  await expect(page.getByRole('cell', { name: '登录失败' })).toBeVisible();
  await expect(page.getByRole('cell', { name: '账号 #1' })).toBeVisible();
  await expect(page.getByText('原因：密码错误')).toBeVisible();
  await expect(page.getByRole('cell', { name: '作废轮次' })).toBeVisible();
  await shot(page, 'audit');
});

test('使用说明详情栏有底色卡片（问题九）', async ({ page }) => {
  await mockTauri(page);
  await login(page);
  await openMenu(page, '使用说明');
  await expect(page.locator('.ant-card').filter({ hasText: '第一步' })).toBeVisible();
  await shot(page, 'help');
});

test('数据重置必须填写管理员密码（问题十二）', async ({ page }) => {
  await mockTauri(page);
  await login(page);
  await openMenu(page, '运维与备份');
  await page.getByRole('button', { name: '数据重置…' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByLabel('重置理由').fill('彩排数据清场');
  await dialog.getByLabel('请输入 RESET 以确认').fill('RESET');
  await dialog.getByRole('button', { name: /重\s*置/ }).click();
  await expect(dialog.getByText('请输入管理员密码')).toBeVisible();
  expect(await callsOf(page, 'data_reset')).toHaveLength(0);
  await dialog.getByLabel('管理员账号').fill('admin');
  await dialog.getByLabel('管理员密码').fill('Adm1nPassw0rd');
  await shot(page, 'data-reset');
  await dialog.getByRole('button', { name: /重\s*置/ }).click();
  await expect.poll(async () => (await callsOf(page, 'data_reset')).length).toBe(1);
  expect((await callsOf(page, 'data_reset'))[0]?.admin).toEqual({ username: 'admin', password: 'Adm1nPassw0rd' });
});

test('列表可翻页并选择每页条数（问题十三）', async ({ page }) => {
  await mockTauri(page);
  await login(page);
  for (const menu of ['名单管理', '奖项管理', '活动管理', '审计日志', '字典管理', '敏感词']) {
    await openMenu(page, menu);
    if (menu !== '敏感词') await expect(page.locator('.ant-pagination-options-size-changer').first()).toBeVisible();
  }
});

test('最小化、全屏与关闭确认（问题一、二）', async ({ page }) => {
  await mockTauri(page);
  await login(page);
  await page.getByRole('button', { name: /最小化/ }).click();
  expect(await callsOf(page, 'window_minimize')).toHaveLength(1);
  await page.keyboard.press('F11');
  await expect.poll(async () => (await callsOf(page, 'window_fullscreen')).length).toBe(1);
  await emit(page, 'window://close-requested');
  await expect(page.getByText('要关闭抽奖系统吗？')).toBeVisible();
  await shot(page, 'close-confirm');
  await page.getByRole('button', { name: '最小化到托盘' }).click();
  expect(await callsOf(page, 'window_to_tray')).toHaveLength(1);
});

test('系统故障给出错误编号并记录现场（问题十四）', async ({ page }) => {
  await mockTauri(page, {}, { prize_page: 'reject' });
  await login(page);
  await openMenu(page, '奖项管理');
  await expect(page.getByText(/错误编号 [0-9A-Z]+-\d+/)).toBeVisible();
  const logs = await callsOf(page, 'client_log');
  expect(logs.length).toBeGreaterThan(0);
  expect(logs[0]?.cmd).toBe('prize_page');
});
