import { expect, test } from '@playwright/test'
import { ensureDashboardLogin } from '../../helpers/api-helpers'

test.describe('Mobile Responsive @dashboard', () => {
  test.use({ viewport: { width: 375, height: 667 } })

  test('MR-01: mobile viewport shows dashboard content', async ({ page }) => {
    await ensureDashboardLogin(page)
    await expect(page.locator('[data-stat="total-endpoints"]')).toBeVisible({ timeout: 10000 })
  })

  test('MR-02: mobile viewport can open the user dropdown', async ({ page }) => {
    await ensureDashboardLogin(page)

    const userButton = page.locator('button:has(svg.lucide-user)').first()
    await expect(userButton).toBeVisible({ timeout: 5000 })
    await userButton.click()

    await expect(page.getByRole('menuitem', { name: /sign out/i })).toBeVisible({
      timeout: 5000,
    })
  })

  test('MR-03: mobile viewport can reach Playground when present', async ({ page }) => {
    await ensureDashboardLogin(page)

    const playgroundLink = page.getByRole('link', { name: /playground/i }).first()
    if (await playgroundLink.isVisible({ timeout: 5000 }).catch(() => false)) {
      await playgroundLink.click()
      await page.waitForLoadState('networkidle')
      await expect(page.locator('body')).toBeVisible()
    }
  })

  test('MR-04: mobile viewport can access LB Playground from the dropdown', async ({ page }) => {
    await ensureDashboardLogin(page)

    const headerBtn = page.locator('#lb-playground-button')
    await expect(headerBtn).not.toBeVisible()

    const userButton = page.locator('button:has(svg.lucide-user)')
    await userButton.click()
    await page.waitForTimeout(300)

    const lbPlaygroundItem = page.locator('[role="menuitem"]:has-text("LB Playground")')
    await expect(lbPlaygroundItem).toBeVisible({ timeout: 5000 })
    await lbPlaygroundItem.click()
    await expect(page).toHaveURL(/#lb-playground/)
  })

  for (const name of ['API Keys', 'Audit log']) {
    test(`mobile navigation opens ${name} and keeps the last update visible`, async ({ page }) => {
      await ensureDashboardLogin(page)
      await expect(page.locator('#last-refreshed')).toHaveText(/Last updated: \d/)
      await page.getByRole('button', { name: 'Navigation', exact: true }).click()
      await page.getByRole('link', { name, exact: true }).click()
      await expect(page.getByRole('main', { name })).toBeVisible()
      await expect(page.locator('#last-refreshed')).toBeVisible()
    })
  }
})
