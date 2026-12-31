import { test, expect } from '../../helpers/playground-diagnostics.fixture'
import { ensureDashboardLogin } from '../../helpers/api-helpers'

const ENDPOINT_ID = '11111111-2222-3333-4444-555555555555'
const MODEL = 'vision-chat'
// A real 1x1 PNG: this suite relies on the browser actually decoding it.
const PNG_BASE64 =
  'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg=='
const PNG_URL = `data:image/png;base64,${PNG_BASE64}`

for (const colorScheme of ['light', 'dark'] as const) {
  for (const playground of [
    { name: 'Endpoint', hash: `playground/${ENDPOINT_ID}`, api: `**/api/endpoints/${ENDPOINT_ID}/chat/completions` },
    { name: 'Load Balancer', hash: 'lb-playground', api: '**/api/dashboard/playground/chat/completions' },
  ]) {
    test.describe(`${playground.name} Playground attachments (${colorScheme}) @playground`, () => {
      test.use({ colorScheme })

      test('attaches a real image and rejects one that cannot be displayed (#1055)', async ({ page }, testInfo) => {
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
        const requests: Array<{ messages: unknown[] }> = []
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

        const imageInput = page.locator('input[type="file"][accept="image/*"]')
        const send = page.getByRole('button', { name: 'Send', exact: true })

        await imageInput.setInputFiles({ name: 'photo.heic', mimeType: 'image/heic', buffer: Buffer.from('not decodable') })
        await expect(page.getByText('Failed to attach image', { exact: true })).toBeVisible()
        await expect(page.getByAltText('photo.heic')).toHaveCount(0)
        await expect(send).toBeDisabled()
        await testInfo.attach(`rejected-${playground.name}-${colorScheme}`, {
          body: await page.screenshot({ animations: 'disabled' }), contentType: 'image/png',
        })

        await imageInput.setInputFiles({ name: 'pixel.png', mimeType: 'image/png', buffer: Buffer.from(PNG_BASE64, 'base64') })
        await expect(page.getByText('Image attached', { exact: true })).toBeVisible()
        const image = page.getByAltText('pixel.png')
        await expect(image).toBeVisible()
        await expect(image).toHaveJSProperty('naturalWidth', 1)
        await testInfo.attach(`attached-${playground.name}-${colorScheme}`, {
          body: await page.screenshot({ animations: 'disabled' }), contentType: 'image/png',
        })

        await page.getByPlaceholder('Type a message or attach files...').fill('Describe this image')
        await page.keyboard.press('Enter')
        await expect(page.getByText('A single pixel', { exact: true })).toBeVisible()
        expect(requests).toHaveLength(1)
        expect(requests[0].messages).toEqual([{
          role: 'user',
          content: [
            { type: 'text', text: 'Describe this image' },
            { type: 'image_url', image_url: { url: PNG_URL } },
          ],
        }])
        // The draft preview is gone; the remaining image is the sent bubble.
        await expect(image).toHaveCount(1)
        await expect(image).toBeVisible()
        await expect(image).toHaveJSProperty('naturalWidth', 1)
      })
    })
  }
}
