import { test, expect } from '@playwright/test';
import { DashboardPage } from '../../pages/dashboard.page';

test.describe('UX Criteria @dashboard @ux', () => {
  let dashboard: DashboardPage;

  test.beforeEach(async ({ page }) => {
    dashboard = new DashboardPage(page);
    await dashboard.goto();
  });

  // --- Click Count Tests (NFR-003: ≤ 2 clicks from Dashboard) ---

  test('UX-01: LB Playground reachable in ≤ 1 click', async ({ page }) => {
    // 1 click: header button
    await dashboard.playgroundButton.click();
    await expect(page).toHaveURL(/#lb-playground/);
  });

  test('UX-02: Audit Log reachable in ≤ 1 click (admin)', async ({ page }) => {
    // 1 click: header button
    await dashboard.auditLogButton.click();
    await expect(page).toHaveURL(/#audit$/);
  });

  test('UX-03: Manage Users reachable in ≤ 2 clicks', async ({ page }) => {
    await page.getByRole('link', { name: 'Users', exact: true }).click();
    await expect(dashboard.userModal).toBeVisible();
  });

  test('UX-04: All sections reachable in ≤ 1 click', async ({ page }) => {
    for (const label of ['Endpoints', 'Models', 'Usage', 'Requests', 'Traffic', 'System']) {
      await page.getByRole('link', { name: 'Overview', exact: true }).click();
      const link = page.getByRole('link', { name: label, exact: true });
      await link.click();
      await expect(link).toHaveAttribute('aria-current', 'page');
    }
  });

  // --- Response Time Tests (NFR-001: < 500ms) ---

  test('UX-05: Navigation response time < 500ms', async ({ page }) => {
    // Measure time to navigate to LB Playground
    const start = Date.now();
    await page.evaluate(() => {
      window.location.hash = 'lb-playground';
    });
    // Wait for the playground sidebar to appear
    await page.locator('#lb-playground-sidebar').waitFor({ state: 'visible', timeout: 5000 });
    const elapsed = Date.now() - start;

    expect(elapsed).toBeLessThan(500);
  });

  // --- Accessibility Tests (NFR-004) ---

  test('UX-06: All header buttons are proper button elements', async ({ page }) => {
    // Verify header interactive elements are <button> elements (semantic HTML)
    // Icon-only buttons (theme-toggle, refresh) may lack visible text but must be <button>
    const nav = page.getByRole('navigation', { name: 'Dashboard' });
    await expect(nav.getByRole('link', { name: 'API Keys' })).toHaveAttribute('href', '#keys');
    await expect(nav.getByRole('link', { name: 'Audit log' })).toHaveAttribute('href', '#audit');
    const buttons = [
      { id: '#theme-toggle', hasText: false },
      { id: '#lb-playground-button', hasText: true },
      { id: '#refresh-button', hasText: false },
    ];

    for (const btn of buttons) {
      const element = page.locator(btn.id);
      if (await element.isVisible({ timeout: 2000 }).catch(() => false)) {
        const tagName = await element.evaluate((el) => el.tagName.toLowerCase());
        expect(tagName, `${btn.id} should be a <button>`).toBe('button');

        if (btn.hasText) {
          const text = await element.textContent();
          expect(text && text.trim().length > 0, `${btn.id} should have text`).toBe(true);
        }
      }
    }
  });

  // --- Keyboard Navigation Tests ---

  test('UX-07: Sidebar navigation works with keyboard', async ({ page }) => {
    const nav = page.getByRole('navigation', { name: 'Dashboard' });
    await nav.getByRole('link', { name: 'Overview' }).focus();
    await page.keyboard.press('Tab');
    await expect(nav.getByRole('link', { name: 'Endpoints' })).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(page.getByRole('main', { name: 'Endpoints' })).toBeVisible();
  });

  test('UX-08: Modals are dismissible via Escape key', async ({ page }) => {
    await dashboard.apiKeysButton.click();
    await page.getByRole('button', { name: 'Create Key' }).click();
    const modal = page.getByRole('dialog', { name: 'Create API Key' });
    await expect(modal).toBeVisible({ timeout: 5000 });

    // Press Escape
    await page.keyboard.press('Escape');
    await expect(modal).not.toBeVisible({ timeout: 5000 });
  });
});
