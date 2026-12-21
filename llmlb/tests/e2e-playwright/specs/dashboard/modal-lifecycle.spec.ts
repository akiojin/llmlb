import { test, expect } from '../../helpers/endpoint.fixture';
import { DashboardPage } from '../../pages/dashboard.page';

test.describe('Modal Lifecycle @dashboard @navigation', () => {
  let dashboard: DashboardPage;

  test.beforeEach(async ({ page }) => {
    dashboard = new DashboardPage(page);
    await dashboard.goto();
  });

  for (const action of ['Cancel', 'Escape']) {
    test(`API key creation closes via ${action}`, async ({ page }) => {
      await dashboard.apiKeysButton.click();
      await page.getByRole('button', { name: 'Create Key' }).click();
      const modal = page.getByRole('dialog', { name: 'Create API Key' });
      await expect(modal).toBeVisible();
      if (action === 'Cancel') await modal.getByRole('button', { name: action }).click();
      else await page.keyboard.press(action);
      await expect(modal).not.toBeVisible();
      await expect(dashboard.apiKeysModal).toBeVisible();
    });
  }

  test('MOD-03: User creation closes via Escape', async ({ page }) => {
    await dashboard.openManageUsersModal();
    await page.getByRole('button', { name: 'Add User' }).click();
    const modal = page.getByRole('dialog', { name: 'Create User' });
    await expect(modal).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(modal).not.toBeVisible();
    await expect(dashboard.userModal).toBeVisible();
  });

  test('MOD-05: Endpoint detail modal opens and closes', async ({ page, endpoint }) => {
    await page.getByPlaceholder('Search by name or URL...').fill(endpoint.name);
    const row = page.getByRole('row').filter({ hasText: endpoint.name });
    await expect(row).toBeVisible();
    await row.locator('button[title="Details"]').click();
    const modal = page.getByRole('dialog');
    await expect(modal.getByLabel('Display Name')).toHaveValue(endpoint.name);
    await modal.getByRole('button', { name: 'Close', exact: true }).first().click();
    await expect(modal).not.toBeVisible();
  });

  test('MOD-06: Request detail modal opens and closes (History tab)', async ({ page, request, endpoint }) => {
    const completion = await request.post('/v1/chat/completions', {
      headers: { Authorization: 'Bearer sk_debug' },
      data: { model: endpoint.model, messages: [{ role: 'user', content: 'modal lifecycle' }] },
    });
    expect(completion.ok()).toBeTruthy();
    // Both links point to history. Exercise the Reports link with the action present.
    await page.route('**/api/dashboard/overview', async route => {
      const response = await route.fetch();
      const overview = await response.json();
      await route.fulfill({ response, json: {
        ...overview,
        action_items: [{ title: 'Failed requests', severity: 'warning', count: 1, detail: 'One failure' }],
      } });
    });
    await dashboard.goto();
    await expect(page.getByRole('link', { name: 'Failed requests', exact: true })).toBeVisible();
    await dashboard.goToHistoryTab();
    await page.unrouteAll({ behavior: 'wait' });
    // Persistence can lag the first fetch. Allow the live dashboard's 10s refresh to run.
    const row = dashboard.getHistoryRows().filter({ hasText: endpoint.model });
    await expect(row).toHaveCount(1, { timeout: 20000 });
    await row.click();
    const requestModal = dashboard.getHistoryDetailModal();
    await expect(requestModal).toBeVisible();
    await expect(requestModal).toContainText(endpoint.model);
    await page.keyboard.press('Escape');
    await expect(requestModal).not.toBeVisible();
  });
});
