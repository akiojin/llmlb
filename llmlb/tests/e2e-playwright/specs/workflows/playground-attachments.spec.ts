import type { Page, TestInfo } from '@playwright/test'
import { test, expect } from '../../helpers/playground-diagnostics.fixture'
import { ensureDashboardLogin } from '../../helpers/api-helpers'

const ENDPOINT_ID = '11111111-2222-3333-4444-555555555555'
const MODEL = 'vision-chat'
// Real 1x1 PNGs: this suite relies on the browser actually decoding them.
const PNG_BASE64 =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='
const OTHER_PNG_BASE64 =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg=='
const dataUrl = (base64: string) => `data:image/png;base64,${base64}`
const pngFile = (name: string, base64 = PNG_BASE64) => ({
  name, mimeType: 'image/png', buffer: Buffer.from(base64, 'base64'),
})
const LOAD_TEST_API = '**/api/dashboard/playground/load-test/chat/completions'
const PLAYGROUNDS = [
  { name: 'Endpoint', hash: `playground/${ENDPOINT_ID}`, api: `**/api/endpoints/${ENDPOINT_ID}/chat/completions` },
  { name: 'Load Balancer', hash: 'lb-playground', api: '**/api/dashboard/playground/chat/completions' },
] as const
type Playground = (typeof PLAYGROUNDS)[number]
type ChatRequest = { messages: unknown[] }

interface DecodeGate { hold: boolean; waiting: Array<() => void> }
type GatedWindow = Window & { __decodeGate: DecodeGate }

/**
 * Makes a slow image decode reproducible: while held, `decode()` still runs the
 * browser's real decoder but reports its result only when the test releases it.
 */
async function installDecodeGate(page: Page) {
  await page.addInitScript(() => {
    const gate: DecodeGate = { hold: false, waiting: [] }
    ;(window as unknown as GatedWindow).__decodeGate = gate
    const decode = HTMLImageElement.prototype.decode
    HTMLImageElement.prototype.decode = function (this: HTMLImageElement) {
      const decoded = decode.call(this)
      if (!gate.hold) return decoded
      return new Promise<void>((resolve, reject) => {
        gate.waiting.push(() => { decoded.then(resolve, reject) })
      })
    }
  })
}
const holdDecodes = (page: Page) =>
  page.evaluate(() => { (window as unknown as GatedWindow).__decodeGate.hold = true })
const heldDecodes = (page: Page) =>
  page.evaluate(() => (window as unknown as GatedWindow).__decodeGate.waiting.length)
const releaseDecodes = (page: Page) => page.evaluate(() => {
  const gate = (window as unknown as GatedWindow).__decodeGate
  gate.hold = false
  gate.waiting.splice(0).forEach((release) => release())
})

type AnnouncingWindow = Window & { __announcements: string[] }

/**
 * Records what toasts hand to screen readers. Each toast is mirrored into a live
 * region for about a second, too briefly to assert on by polling the page.
 */
async function recordAnnouncements(page: Page) {
  await page.addInitScript(() => {
    const announced: string[] = []
    ;(window as unknown as AnnouncingWindow).__announcements = announced
    new MutationObserver(() => {
      for (const region of document.querySelectorAll('[role="status"][aria-live="assertive"]')) {
        const text = region.textContent ?? ''
        if (text && !announced.includes(text)) announced.push(text)
      }
    }).observe(document, { childList: true, subtree: true, characterData: true })
  })
}
const announcements = (page: Page) =>
  page.evaluate(() => (window as unknown as AnnouncingWindow).__announcements)

/** Opens a Playground on stubbed models and records the chat requests it sends. */
async function openPlayground(page: Page, playground: Playground, colorScheme: 'light' | 'dark') {
  await installDecodeGate(page)
  await recordAnnouncements(page)
  await page.route(`**/api/endpoints/${ENDPOINT_ID}`, (route) => route.fulfill({ json: {
    id: ENDPOINT_ID, name: 'vision-node', base_url: 'http://192.0.2.1:8080', status: 'online',
    endpoint_type: 'xllm', health_check_interval_secs: 30, inference_timeout_secs: 600,
    error_count: 0, registered_at: '2026-10-01T00:00:00Z', model_count: 1,
    total_requests: 0, successful_requests: 0, failed_requests: 0,
  } }))
  await page.route(`**/api/endpoints/${ENDPOINT_ID}/models`, (route) => route.fulfill({ json: {
    endpoint_id: ENDPOINT_ID, models: [{ model_id: MODEL }],
  } }))
  await page.route('**/api/dashboard/playground/models', (route) => route.fulfill({ json: {
    object: 'list',
    data: [{ id: MODEL, object: 'model', created: 0, owned_by: 'load balancer', lifecycle_status: 'registered', ready: true }],
  } }))
  const requests: ChatRequest[] = []
  await page.route(playground.api, (route) => {
    requests.push(route.request().postDataJSON())
    return route.fulfill({
      contentType: 'text/event-stream',
      body: `data: ${JSON.stringify({ choices: [{ delta: { content: 'A single pixel' } }] })}\n\ndata: [DONE]\n\n`,
    })
  })

  await ensureDashboardLogin(page)
  await page.evaluate((hash) => { window.location.hash = hash }, playground.hash)
  await expect(page.getByRole('combobox')).toHaveText(MODEL)
  if (colorScheme === 'dark') {
    await expect(page.locator('html')).toHaveClass(/\bdark\b/)
  } else {
    await expect(page.locator('html')).not.toHaveClass(/\bdark\b/)
  }
  return {
    requests,
    imageInput: page.locator('input[type="file"][accept="image/*"]'),
    prompt: page.locator('textarea'),
    send: page.getByRole('button', { name: 'Send', exact: true }),
  }
}

async function attachScreenshot(page: Page, testInfo: TestInfo, name: string) {
  await testInfo.attach(name, { body: await page.screenshot({ animations: 'disabled' }), contentType: 'image/png' })
}

const messageWithImage = (text: string, base64: string) => [{
  role: 'user',
  content: [
    { type: 'text', text },
    { type: 'image_url', image_url: { url: dataUrl(base64) } },
  ],
}]

for (const colorScheme of ['light', 'dark'] as const) {
  for (const playground of PLAYGROUNDS) {
    test.describe(`${playground.name} Playground attachments (${colorScheme}) @playground`, () => {
      test.use({ colorScheme })

      test('attaches a real image and rejects one that cannot be displayed (#1055)', async ({ page }, testInfo) => {
        const { requests, imageInput, send } = await openPlayground(page, playground, colorScheme)

        await imageInput.setInputFiles({ name: 'photo.heic', mimeType: 'image/heic', buffer: Buffer.from('not decodable') })
        await expect(page.getByText('Failed to attach image', { exact: true })).toBeVisible()
        await expect(page.getByAltText('photo.heic')).toHaveCount(0)
        await expect(send).toBeDisabled()
        await attachScreenshot(page, testInfo, `rejected-${playground.name}-${colorScheme}`)

        await imageInput.setInputFiles(pngFile('pixel.png'))
        await expect(page.getByText('Image attached', { exact: true })).toBeVisible()
        const image = page.getByAltText('pixel.png')
        await expect(image).toBeVisible()
        await expect(image).toHaveJSProperty('naturalWidth', 1)
        await attachScreenshot(page, testInfo, `attached-${playground.name}-${colorScheme}`)

        await page.getByPlaceholder('Type a message or attach files...').fill('Describe this image')
        await page.keyboard.press('Enter')
        await expect(page.getByText('A single pixel', { exact: true })).toBeVisible()
        expect(requests).toHaveLength(1)
        expect(requests[0].messages).toEqual(messageWithImage('Describe this image', PNG_BASE64))
        // The draft preview is gone; the remaining image is the sent bubble.
        await expect(image).toHaveCount(1)
        await expect(image).toBeVisible()
        await expect(image).toHaveJSProperty('naturalWidth', 1)
      })

      test('drops an image still decoding when the chat is cleared and sends only the next one (#1055)', async ({ page }, testInfo) => {
        const { requests, imageInput, prompt } = await openPlayground(page, playground, colorScheme)

        await holdDecodes(page)
        await imageInput.setInputFiles(pngFile('stale.png'))
        await expect.poll(() => heldDecodes(page)).toBe(1)
        await page.getByRole('button', { name: 'Clear Chat' }).click()
        await expect(page.getByText('Chat cleared', { exact: true })).toBeVisible()

        // Attached to the new conversation while the cleared one is still decoding.
        await imageInput.setInputFiles(pngFile('next.png', OTHER_PNG_BASE64))
        await expect.poll(() => heldDecodes(page)).toBe(2)
        await releaseDecodes(page)

        const next = page.getByAltText('next.png')
        await expect(next).toBeVisible()
        await expect(next).toHaveJSProperty('naturalWidth', 1)
        await expect(page.getByAltText('stale.png')).toHaveCount(0)
        await attachScreenshot(page, testInfo, `cleared-${playground.name}-${colorScheme}`)

        await prompt.fill('Describe this image')
        await page.keyboard.press('Enter')
        await expect(page.getByText('A single pixel', { exact: true })).toBeVisible()
        expect(requests).toHaveLength(1)
        expect(requests[0].messages).toEqual(messageWithImage('Describe this image', OTHER_PNG_BASE64))
        await expect(next).toHaveCount(1)
        await expect(page.getByAltText('stale.png')).toHaveCount(0)
      })
    })
  }

  test.describe(`Load Balancer Playground load test with a chat draft (${colorScheme}) @playground`, () => {
    test.use({ colorScheme })
    const playground = PLAYGROUNDS[1]

    async function openWithLoadTest(page: Page) {
      const loadTestRequests: ChatRequest[] = []
      await page.route(LOAD_TEST_API, (route) => {
        loadTestRequests.push(route.request().postDataJSON())
        return route.fulfill({ json: { choices: [{ message: { role: 'assistant', content: 'ok' } }] } })
      })
      return { ...(await openPlayground(page, playground, colorScheme)), loadTestRequests }
    }

    async function expectLoadTestRefused(page: Page) {
      await page.getByRole('button', { name: 'Start Load Test' }).click()
      // The reason is shown in the notification region and, separately, read aloud.
      const notifications = page.getByRole('region', { name: 'Notifications (F8)' })
      await expect(notifications.getByText('Attachments are not supported', { exact: true })).toBeVisible()
      await expect(notifications.getByText(/^Load Test sends text only\./)).toBeVisible()
      await expect.poll(() => announcements(page)).toContainEqual(
        expect.stringMatching(/Attachments are not supported.*Load Test sends text only\./))
    }

    test('refuses to start while the draft holds an image and keeps the draft (#1055)', async ({ page }, testInfo) => {
      const { requests, loadTestRequests, imageInput, prompt } = await openWithLoadTest(page)
      const image = page.getByAltText('pixel.png')

      await imageInput.setInputFiles(pngFile('pixel.png'))
      await expect(image).toBeVisible()
      await prompt.fill('Describe this image')

      await page.getByRole('button', { name: 'Load Test', exact: true }).click()
      await expectLoadTestRefused(page)
      await expect(prompt).toHaveValue('Describe this image')
      await expect(image).toBeVisible()
      await expect(image).toHaveJSProperty('naturalWidth', 1)
      await attachScreenshot(page, testInfo, `load-test-refused-${colorScheme}`)

      await page.getByRole('button', { name: 'Chat', exact: true }).click()
      await prompt.press('Enter')
      await expect(page.getByText('A single pixel', { exact: true })).toBeVisible()
      expect(requests).toHaveLength(1)
      expect(requests[0].messages).toEqual(messageWithImage('Describe this image', PNG_BASE64))
      expect(loadTestRequests).toEqual([])
    })

    test('refuses to start while a selected image is still decoding (#1055)', async ({ page }) => {
      const { requests, loadTestRequests, imageInput, prompt } = await openWithLoadTest(page)
      const image = page.getByAltText('pixel.png')

      await holdDecodes(page)
      await imageInput.setInputFiles(pngFile('pixel.png'))
      await expect.poll(() => heldDecodes(page)).toBe(1)
      await prompt.fill('Describe this image')

      await page.getByRole('button', { name: 'Load Test', exact: true }).click()
      await expectLoadTestRefused(page)
      await expect(prompt).toHaveValue('Describe this image')

      await releaseDecodes(page)
      await expect(image).toBeVisible()
      await page.getByRole('button', { name: 'Chat', exact: true }).click()
      await prompt.press('Enter')
      await expect(page.getByText('A single pixel', { exact: true })).toBeVisible()
      expect(requests).toHaveLength(1)
      expect(requests[0].messages).toEqual(messageWithImage('Describe this image', PNG_BASE64))
      expect(loadTestRequests).toEqual([])
    })
  })
}
