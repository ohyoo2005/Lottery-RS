import { expect, test, type Page } from '@playwright/test';
import { callsOf, displayState, emit, login, mockTauri, openMenu, winners } from './mock';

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
  await page.locator('.ant-select').first().click();
  await page.getByTitle(/2027 新春年会/).click();
  await page.getByRole('button', { name: '开始开奖' }).click();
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
    stage_assets_get: { assets: [{ kind: 'stage_background', mime: 'image/png', dataBase64: png }], sfxEnabled: true, sfxTheme: 'drum', musicEnabled: false, volume: 50, spinSecs: 1, showDepartment: false, showRemaining: true },
  });
  await page.goto('/#/display');
    await page.getByText('等待管理端推送数据…').waitFor();
  await emit(page, 'display://cfg', displayState({ winners: winners(3) }));
  await expect(page.getByTestId('stage')).toHaveCSS('background-image', /data:image\/png/);
  await expect(page.getByText('研发部')).toHaveCount(0);
  await page.getByRole('button', { name: '关闭声音' }).click();
  await expect(page.getByRole('button', { name: '打开声音' })).toBeVisible();
});
