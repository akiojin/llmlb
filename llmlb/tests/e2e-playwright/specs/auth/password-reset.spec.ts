import { test, expect, type Page } from '@playwright/test';
import { LoginPage } from '../../pages/auth.page';

/**
 * Forgot / Reset Password screens (SPEC #580 US-008, Issue #695)
 *
 * A reset request is only recorded; an administrator sets the new password. The server never
 * returns reset tokens to the browser, so flows that need a *valid* token stub the reset API. Contract tests cover the
 * token lifecycle itself (issue / expiry / single use).
 */

const FORGOT_URL = /\/dashboard\/forgot-password\.html/;
const RESET_URL = /\/dashboard\/reset-password\.html/;
const NEW_PASSWORD = 'ResetPassw0rd';

function resetForm(page: Page) {
  return {
    token: page.locator('#reset-token'),
    newPassword: page.locator('#new-password'),
    confirmPassword: page.locator('#confirm-password'),
    submit: page.locator('button[type="submit"]'),
  };
}

for (const colorScheme of ['light', 'dark'] as const) {
  test.describe(`Password Reset Pages (${colorScheme}) @dashboard @auth`, () => {
    test.use({ colorScheme });

    let pageErrors: string[];
    let consoleErrors: string[];
    let expectedHttpErrors: Map<string, number>;

    test.beforeEach(async ({ page, baseURL }) => {
      pageErrors = [];
      consoleErrors = [];
      expectedHttpErrors = new Map();
      page.on('pageerror', (err) => pageErrors.push(err.message));
      page.on('console', (message) => {
        if (message.type() !== 'error') return;
        // Only the exact endpoint URL and status deliberately exercised by this test.
        const expected = [...expectedHttpErrors].some(
          ([pathname, status]) =>
            message.location().url === new URL(pathname, baseURL).href &&
            message.text().startsWith(
              `Failed to load resource: the server responded with a status of ${status} (`
            )
        );
        if (!expected) consoleErrors.push(message.text());
      });
    });

    test.afterEach(async ({ page }) => {
      await page.close();
      expect(pageErrors, 'no uncaught page errors').toEqual([]);
      expect(consoleErrors, 'no unexpected console errors').toEqual([]);
    });

    test('PR-01: login page links to the forgot password screen', async ({ page }) => {
      const loginPage = new LoginPage(page);
      await loginPage.goto();

      await page.getByRole('link', { name: 'Forgot password?' }).click();
      await page.waitForURL(FORGOT_URL, { timeout: 10000 });
      await expect(page.getByText('Forgot Password', { exact: true }).first()).toBeVisible();
      await expect(page.locator('#email')).toHaveAttribute('type', 'email');
    });

    test('PR-02: requesting a reset shows the same confirmation for any email', async ({ page }) => {
      let forgotRequests = 0;
      page.on('request', (req) => {
        if (req.url().includes('/api/auth/forgot-password')) forgotRequests += 1;
      });

      await page.goto('/dashboard/forgot-password.html');
      const submit = page.locator('button[type="submit"]');
      await expect(submit).toBeDisabled();

      const email = `nobody-${Date.now()}@example.com`;
      await page.locator('#email').fill(email);
      const responsePromise = page.waitForResponse('**/api/auth/forgot-password');
      await submit.click();
      const response = await responsePromise;
      expect(response.status()).toBe(202);
      const body = await response.json();
      expect(body.token, 'token must never reach the browser').toBeUndefined();

      await expect(page.getByText('Reset requested', { exact: true })).toBeVisible({ timeout: 15000 });
      await expect(
        page.getByText('Ask your administrator to set a new password for you.', {
          exact: false,
        })
      ).toBeVisible();
      expect(forgotRequests).toBe(1);

      await expect(page.getByRole('link', { name: 'I have a reset link' })).toHaveCount(0);
      await page.getByRole('link', { name: 'Back to sign in' }).click();
      await page.waitForURL(/\/dashboard\/login\.html/, { timeout: 10000 });
    });

    test('PR-03: an unknown or expired token is rejected by the server', async ({ page }) => {
      expectedHttpErrors.set('/api/auth/reset-password', 400);
      await page.goto('/dashboard/reset-password.html#token=not-a-real-token');

      const form = resetForm(page);
      // Token came from the link, so no manual token field and the fragment is stripped
      await expect(form.token).toHaveCount(0);
      await expect(page).toHaveURL(/\/dashboard\/reset-password\.html$/);

      await form.newPassword.fill(NEW_PASSWORD);
      await form.confirmPassword.fill(NEW_PASSWORD);
      const responsePromise = page.waitForResponse('**/api/auth/reset-password');
      await form.submit.click();
      expect((await responsePromise).status()).toBe(400);

      await expect(page.getByText('Reset link is invalid or expired', { exact: true })).toBeVisible({
        timeout: 15000,
      });
      await expect(page).toHaveURL(RESET_URL);
    });

    test('PR-04: weak or mismatched passwords never reach the server', async ({ page }) => {
      let resetRequests = 0;
      page.on('request', (req) => {
        if (req.url().includes('/api/auth/reset-password')) resetRequests += 1;
      });

      await page.goto('/dashboard/reset-password.html#token=some-token');
      const form = resetForm(page);

      await form.newPassword.fill('weakpass');
      await form.confirmPassword.fill('weakpass');
      await form.submit.click();
      await expect(page.getByText('Password too weak', { exact: true })).toBeVisible({ timeout: 15000 });

      await form.newPassword.fill(NEW_PASSWORD);
      await form.confirmPassword.fill(`${NEW_PASSWORD}x`);
      await form.submit.click();
      await expect(page.getByText('Passwords do not match', { exact: true })).toBeVisible({
        timeout: 15000,
      });

      expect(resetRequests).toBe(0);
    });

    test('PR-05: a valid link resets the password and leads back to sign in', async ({ page }) => {
      let sentBody: Record<string, unknown> | null = null;
      await page.route('**/api/auth/reset-password', async (route) => {
        sentBody = route.request().postDataJSON();
        await route.fulfill({ status: 204 });
      });

      await page.goto('/dashboard/reset-password.html#token=link-token-123');
      const form = resetForm(page);
      await expect(form.submit).toBeDisabled();
      await form.newPassword.fill(NEW_PASSWORD);
      await form.confirmPassword.fill(NEW_PASSWORD);
      await expect(form.submit).toBeEnabled();
      await form.submit.click();

      await expect(page.getByText('Password updated', { exact: true })).toBeVisible({ timeout: 15000 });
      expect(sentBody).toEqual({ token: 'link-token-123', new_password: NEW_PASSWORD });

      await page.getByRole('link', { name: 'Go to sign in' }).click();
      await page.waitForURL(/\/dashboard\/login\.html/, { timeout: 10000 });
    });

    test('PR-06: a token can be pasted when opening the page without a link', async ({ page }) => {
      let sentBody: Record<string, unknown> | null = null;
      await page.route('**/api/auth/reset-password', async (route) => {
        sentBody = route.request().postDataJSON();
        await route.fulfill({ status: 204 });
      });

      await page.goto('/dashboard/reset-password.html');
      const form = resetForm(page);
      await form.newPassword.fill(NEW_PASSWORD);
      await form.confirmPassword.fill(NEW_PASSWORD);
      await expect(form.submit).toBeDisabled();
      await form.token.fill('  pasted-token  ');
      await form.submit.click();

      await expect(page.getByText('Password updated', { exact: true })).toBeVisible({ timeout: 15000 });
      expect(sentBody).toEqual({ token: 'pasted-token', new_password: NEW_PASSWORD });
    });
  });
}
