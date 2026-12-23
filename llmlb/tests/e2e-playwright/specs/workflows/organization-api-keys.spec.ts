import { openDashboardRoute } from '../../helpers/api-helpers'
import { test, expect, type APIRequestContext, type Browser, type Page } from '@playwright/test'

// Issue #1031: who sees, issues, stops and revokes keys, by role, against the real server.
// Keys appear once in a response and on the page, so nothing of these pages is recorded.
test.use({ trace: 'off', video: 'off', screenshot: 'off' })

const PASSWORD = 'Organization-keys-e2e-1'

interface Account { id: string; username: string; token: string }

async function login(request: APIRequestContext, username: string, password: string): Promise<string> {
  const response = await request.post('/api/auth/login', { data: { username, password } })
  expect(response.ok()).toBeTruthy()
  return ((await response.json()) as { token: string }).token
}

async function send(request: APIRequestContext, token: string, method: string, path: string, data?: unknown) {
  const response = await request.fetch(path, {
    method, data, headers: { Authorization: `Bearer ${token}` },
  })
  return { status: response.status(), body: await response.json().catch(() => null) }
}

async function infers(request: APIRequestContext, key: string): Promise<number> {
  return (await request.get('/v1/models', { headers: { Authorization: `Bearer ${key}` } })).status()
}

/** A page signed in as `account`, in its own context. */
async function open(browser: Browser, baseURL: string | undefined, account: Account, colorScheme: 'light' | 'dark'): Promise<Page> {
  const context = await browser.newContext({ baseURL, colorScheme, locale: 'en-US', viewport: { width: 1440, height: 1000 } })
  expect((await context.request.post('/api/auth/login', {
    data: { username: account.username, password: PASSWORD },
  })).ok()).toBeTruthy()
  const page = await context.newPage()
  page.setDefaultTimeout(10_000)
  await page.goto('/dashboard/')
  await expect(page.locator('#theme-toggle')).toBeVisible({ timeout: 15000 })
  if (colorScheme === 'dark') await expect(page.locator('html')).toHaveClass(/\bdark\b/)
  else await expect(page.locator('html')).not.toHaveClass(/\bdark\b/)
  return page
}

for (const colorScheme of ['light', 'dark'] as const) {
  test(`keys follow the role of the account (${colorScheme}) @api-keys`, async ({ baseURL, browser, request }) => {
    test.setTimeout(120_000)
    const suffix = `${colorScheme}-${Date.now()}`
    const names = { a: `East ${suffix}`, b: `West ${suffix}` }
    const debug = await login(request, 'admin', 'test')
    const account = async (label: string, role: string): Promise<Account> => {
      const username = `${label}-${suffix}@example.com`
      const created = await send(request, debug, 'POST', '/api/users', { username, role })
      expect(created.status).toBe(201)
      const first = await login(request, username, created.body.generated_password)
      expect((await send(request, first, 'PUT', '/api/auth/change-password', {
        current_password: created.body.generated_password, new_password: PASSWORD,
      })).status).toBeLessThan(300)
      return { id: created.body.user.id, username, token: await login(request, username, PASSWORD) }
    }
    const root = await account('root', 'admin')
    const manager = await account('manager', 'viewer')
    const member = await account('member', 'viewer')
    const organization = async (name: string) => {
      const created = await send(request, root.token, 'POST', '/api/organizations', {
        name, administrators: [{ user_id: root.id }],
      })
      expect(created.status).toBe(201)
      return created.body.organization.id as string
    }
    const a = await organization(names.a)
    const b = await organization(names.b)
    const join = async (id: string, user: Account, role: string) => {
      expect((await send(request, root.token, 'POST', `/api/organizations/${id}/invitations`, { email: user.username, role })).status).toBe(201)
      const mine = await send(request, user.token, 'GET', '/api/me/organizations')
      for (const invitation of mine.body.invitations) {
        expect((await send(request, user.token, 'POST', `/api/me/invitations/${invitation.id}/accept`)).status).toBe(204)
      }
    }
    await join(a, manager, 'admin')
    await join(b, manager, 'member')
    await join(a, member, 'member')
    await join(b, member, 'member')

    // A global administrator creates a service account and issues keys on the page.
    const rootPage = await open(browser, baseURL, root, colorScheme)
    await rootPage.getByRole('link', { name: 'Users', exact: true }).click()
    await rootPage.getByRole('button', { name: 'Add Service Account' }).click()
    const serviceForm = rootPage.getByRole('dialog', { name: 'Create Service Account' })
    await serviceForm.getByLabel('Name').fill(`batch-${suffix}`)
    await serviceForm.getByLabel(names.a).check()
    await serviceForm.getByRole('button', { name: 'Create', exact: true }).click()
    await expect(rootPage.getByRole('row').filter({ hasText: `batch-${suffix}` })).toContainText('Service account')

    const issue = async (name: string, kind: string, org: string, user: string) => {
      await rootPage.getByRole('link', { name: 'API Keys', exact: true }).click()
      await rootPage.getByRole('button', { name: 'Create Key' }).click()
      const form = rootPage.getByRole('dialog', { name: 'Create API Key' })
      await expect(form.getByLabel('Expires in')).toHaveValue('90')
      await expect(form.getByLabel('Expires in').locator('option')).toHaveText(['30 days', '90 days', '1 year (365 days)'])
      await form.getByLabel('Name', { exact: true }).fill(name)
      await form.getByLabel('Kind').selectOption(kind)
      await form.getByLabel('Organization', { exact: true }).selectOption({ label: org })
      await form.getByLabel('User', { exact: true }).selectOption({ label: user })
      const response = rootPage.waitForResponse((r) => r.url().endsWith('/api/me/api-keys') && r.request().method() === 'POST')
      await form.getByRole('button', { name: 'Create', exact: true }).click()
      const issued = await (await response).json()
      await expect(rootPage.getByText('API Key Created Successfully')).toBeVisible()
      expect(await infers(request, issued.key)).toBe(200)
      return issued as { id: string; key: string; key_prefix: string }
    }
    const shared = await issue(`shared-${suffix}`, 'shared', names.a, `batch-${suffix} (service account)`)
    const personal = await issue(`personal-${suffix}`, 'personal', names.a, member.username)
    const west = await issue(`west-${suffix}`, 'shared', names.b, member.username)
    const sharedRow = rootPage.getByRole('row').filter({ hasText: `shared-${suffix}` })
    for (const text of [names.a, root.username, 'Shared', 'Active']) await expect(sharedRow).toContainText(text)
    // The full key is gone after a reload.
    await rootPage.reload()
    await expect(sharedRow).toBeVisible()
    expect((await rootPage.content()).includes(west.key)).toBe(false)

    // An administrator of A sees A only, without the issuer's name, and stops the shared key.
    const managerPage = await open(browser, baseURL, manager, colorScheme)
    await managerPage.getByRole('link', { name: 'API Keys', exact: true }).click()
    const list = managerPage.getByRole('main', { name: 'API Keys' })
    await expect(list.getByText(`personal-${suffix}`)).toBeVisible()
    await expect(list.getByRole('cell', { name: 'Global administrator' })).toHaveCount(2)
    await expect(list).not.toContainText(root.username)
    await expect(list).not.toContainText(`west-${suffix}`)
    await expect(list.getByRole('button', { name: 'Create Key' })).toHaveCount(0)
    await expect(list.getByRole('button', { name: `Stop personal-${suffix}` })).toHaveCount(0)
    await list.getByRole('button', { name: `Stop shared-${suffix}` }).click()
    const question = managerPage.getByRole('alertdialog', { name: 'Stop API Key' })
    for (const text of [names.a, `shared-${suffix}`, shared.key_prefix, 'The next request with this key is refused']) {
      await expect(question).toContainText(text)
    }
    await question.getByRole('button', { name: 'Stop', exact: true }).click()
    await expect(list.getByRole('row').filter({ hasText: `shared-${suffix}` })).toContainText('Revoked')
    expect(await infers(request, shared.key)).toBe(401)
    expect(await infers(request, personal.key)).toBe(200)
    expect(await infers(request, west.key)).toBe(200)
    await managerPage.reload()
    await expect(list.getByRole('row').filter({ hasText: `shared-${suffix}` })).toContainText('Revoked')

    // Losing the role removes the list without a sign-in.
    expect((await send(request, root.token, 'PUT', `/api/organizations/${a}/members/${manager.id}`, { role: 'member' })).status).toBeLessThan(300)
    await list.getByRole('button', { name: 'Refresh API keys' }).click()
    await expect(list.getByText('You do not administer any organization.')).toBeVisible()
    await expect(list).not.toContainText(`personal-${suffix}`)

    // A member has neither the entry nor a list behind the address.
    const memberPage = await open(browser, baseURL, member, colorScheme)
    await expect(memberPage.getByRole('link', { name: 'Organizations' })).toBeVisible()
    await expect(memberPage.getByRole('link', { name: 'API Keys' })).toHaveCount(0)
    await openDashboardRoute(memberPage, 'keys')
    await expect(memberPage.getByText('You do not administer any organization.')).toBeVisible()
    expect((await send(request, member.token, 'GET', `/api/organizations/${a}/api-keys`)).status).toBe(404)

    // The global administrator revokes a personal key, and archiving states and stops the rest.
    await rootPage.getByRole('button', { name: `Revoke personal-${suffix}` }).click()
    await rootPage.getByRole('alertdialog', { name: 'Revoke API Key' }).getByRole('button', { name: 'Revoke', exact: true }).click()
    await expect(rootPage.getByRole('row').filter({ hasText: `personal-${suffix}` })).toContainText('Revoked')
    expect(await infers(request, personal.key)).toBe(401)
    await rootPage.getByRole('link', { name: 'Organizations', exact: true }).click()
    await rootPage.getByRole('combobox', { name: 'Current organization' }).selectOption(b)
    await rootPage.getByText('Archive organization', { exact: true }).click()
    await expect(rootPage.getByText(/Revokes 1 active API keys/)).toBeVisible()
    await rootPage.getByLabel(`Enter ${names.b} to confirm`).fill(names.b)
    await rootPage.getByRole('button', { name: 'Archive', exact: true }).click()
    await expect(rootPage.getByText('Organization archived.')).toBeVisible()
    expect(await infers(request, west.key)).toBe(401)
    for (const page of [rootPage, managerPage, memberPage]) await page.context().close()
  })
}
