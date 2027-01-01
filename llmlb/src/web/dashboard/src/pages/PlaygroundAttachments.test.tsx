import { act, fireEvent, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { chatApi, dashboardApi, endpointsApi } from '@/lib/api'
import { deferred, renderPage } from '@/test/render'
import EndpointPlayground from './EndpointPlayground'
import LoadBalancerPlayground from './LoadBalancerPlayground'

// Issue #1055: an attachment either reaches the request, visibly, or is
// reported as an error. Both Playgrounds share this contract.
const CHAT_MODEL = 'vision-chat'
const IMAGE_MODEL = 'image-generator'
const PNG_DATA_URL = 'data:image/png;base64,UE5H'

function stubEndpointApi() {
  vi.spyOn(endpointsApi, 'get').mockResolvedValue({
    id: 'ep-42', name: 'gpu-node-1', base_url: 'http://gpu-node-1:8080', status: 'online',
    endpoint_type: 'xllm', health_check_interval_secs: 30, inference_timeout_secs: 600,
    error_count: 0, registered_at: '2026-10-01T00:00:00Z', model_count: 2,
    total_requests: 0, successful_requests: 0, failed_requests: 0,
  })
  vi.spyOn(endpointsApi, 'getModels').mockResolvedValue({
    endpoint_id: 'ep-42',
    models: [
      { model_id: CHAT_MODEL, capabilities: ['chat'] },
      { model_id: IMAGE_MODEL, capabilities: ['image_generation'] },
    ],
  })
  const chat = vi.spyOn(endpointsApi, 'chatCompletions').mockResolvedValue(null)
  const generate = vi.spyOn(endpointsApi, 'imageGenerations').mockResolvedValue({ created: 1, data: [] })
  renderPage(<EndpointPlayground endpointId="ep-42" onBack={vi.fn()} />)
  return { sentMessages: () => chat.mock.calls[0][1].messages, chat, generate }
}

function stubLoadBalancerApi() {
  const capabilities = {
    chat_completion: false, completion: false, embeddings: false, fine_tune: false,
    inference: false, text_to_speech: false, speech_to_text: false, image_generation: true,
  }
  const base = { object: 'model', created: 0, owned_by: 'router', lifecycle_status: 'registered', ready: true } as const
  vi.spyOn(chatApi, 'getModels').mockResolvedValue({
    object: 'list',
    data: [{ ...base, id: CHAT_MODEL }, { ...base, id: IMAGE_MODEL, capabilities }],
  })
  vi.spyOn(dashboardApi, 'getRequestResponses').mockResolvedValue({
    records: [], total_count: 0, page: 1, per_page: 100,
  })
  const chat = vi.spyOn(chatApi, 'complete').mockResolvedValue(null)
  const generate = vi.spyOn(chatApi, 'generateImage').mockResolvedValue({ created: 1, data: [] })
  renderPage(<LoadBalancerPlayground onBack={vi.fn()} />)
  return { sentMessages: () => chat.mock.calls[0][0].messages, chat, generate }
}

const decode = vi.fn<() => Promise<void>>()
const png = (name = 'cat.png', bytes = 'PNG') => new File([bytes], name, { type: 'image/png' })
const imagePart = (bytes: string) => ({ type: 'image_url', image_url: { url: `data:image/png;base64,${btoa(bytes)}` } })
const promptInput = () => screen.getByPlaceholderText('Type a message or attach files...')
const sendButton = () => screen.getByRole('button', { name: 'Send' })
// A toast's text is briefly mirrored to a screen-reader live region; this is the visible one.
const notifications = () => within(screen.getByRole('region', { name: /^Notifications/ }))
const fileInput = (kind: 'image' | 'audio') =>
  document.querySelector<HTMLInputElement>(`input[type="file"][accept="${kind}/*"]`)!

async function selectModel(id: string) {
  const user = userEvent.setup()
  await user.click(screen.getByRole('combobox'))
  await user.click(await screen.findByRole('option', { name: id }))
}

describe.each([
  ['Endpoint Playground', stubEndpointApi],
  ['Load Balancer Playground', stubLoadBalancerApi],
])('%s attachments', (_name, setup) => {
  beforeEach(() => {
    // jsdom does not decode images; the browser's verdict is the test input.
    decode.mockReset().mockResolvedValue(undefined)
    Object.defineProperty(HTMLImageElement.prototype, 'decode', { configurable: true, value: decode })
  })

  afterEach(() => {
    Reflect.deleteProperty(HTMLImageElement.prototype, 'decode')
  })

  async function renderReady() {
    const api = setup()
    await waitFor(() => expect(screen.getByRole('combobox')).toHaveTextContent(CHAT_MODEL))
    return { ...api, user: userEvent.setup() }
  }

  it('previews an attached image and sends it with the message', async () => {
    const { user, sentMessages } = await renderReady()

    await user.upload(fileInput('image'), png())

    expect(await screen.findByText('Image attached')).toBeInTheDocument()
    expect(screen.getByAltText('cat.png')).toHaveAttribute('src', PNG_DATA_URL)

    await user.type(promptInput(), 'Describe it')
    await user.click(sendButton())

    await waitFor(() => expect(sentMessages()).toEqual([{
      role: 'user',
      content: [
        { type: 'text', text: 'Describe it' },
        { type: 'image_url', image_url: { url: PNG_DATA_URL } },
      ],
    }]))
    // The only copy left on screen is the one in the sent bubble.
    expect(screen.getByAltText('cat.png')).toHaveAttribute('src', PNG_DATA_URL)
  })

  it('reports an image the browser cannot decode instead of claiming it is attached', async () => {
    decode.mockRejectedValue(new DOMException('The source image cannot be decoded.', 'EncodingError'))
    const { user } = await renderReady()

    await user.upload(fileInput('image'), new File(['HEIC'], 'photo.heic', { type: 'image/heic' }))

    expect(await screen.findByText('Failed to attach image')).toBeInTheDocument()
    expect(notifications().getByText(/photo\.heic/)).toBeInTheDocument()
    expect(screen.queryByText('Image attached')).not.toBeInTheDocument()
    expect(screen.queryByAltText('photo.heic')).not.toBeInTheDocument()
    expect(sendButton()).toBeDisabled()
  })

  it.each(['image', 'audio'] as const)('reports an %s file that cannot be read', async (kind) => {
    vi.spyOn(FileReader.prototype, 'readAsDataURL').mockImplementation(function (this: FileReader) {
      queueMicrotask(() => this.dispatchEvent(new ProgressEvent('error')))
    })
    const { user } = await renderReady()

    await user.upload(fileInput(kind), new File(['x'], `gone.${kind}`, { type: `${kind}/x` }))

    expect(await screen.findByText(`Failed to attach ${kind}`)).toBeInTheDocument()
    expect(sendButton()).toBeDisabled()
  })

  it('does not send until a selected image has finished loading', async () => {
    const decoding = deferred<void>()
    decode.mockReturnValue(decoding.promise)
    const { user, chat, sentMessages } = await renderReady()

    await user.type(promptInput(), 'Describe it')
    await user.upload(fileInput('image'), png())
    await waitFor(() => expect(decode).toHaveBeenCalled())
    expect(sendButton()).toBeDisabled()
    await user.type(promptInput(), '{Enter}')
    expect(chat).not.toHaveBeenCalled()
    expect(promptInput()).toHaveValue('Describe it')

    await act(async () => decoding.resolve())
    await user.click(sendButton())

    await waitFor(() => expect(sentMessages()[0].content).toContainEqual(
      { type: 'image_url', image_url: { url: PNG_DATA_URL } },
    ))
  })

  it('drops an image still loading when the chat is cleared and keeps the one attached next', async () => {
    const stale = deferred<void>()
    decode.mockReturnValueOnce(stale.promise)
    const { user, sentMessages } = await renderReady()

    await user.upload(fileInput('image'), png('stale.png', 'OLD'))
    await waitFor(() => expect(decode).toHaveBeenCalledOnce())
    await user.click(screen.getByRole('button', { name: 'Clear Chat' }))
    await user.upload(fileInput('image'), png('next.png', 'NEW'))
    expect(await screen.findByAltText('next.png')).toBeInTheDocument()
    await act(async () => stale.resolve())

    expect(screen.queryByAltText('stale.png')).not.toBeInTheDocument()
    expect(screen.getByAltText('next.png')).toBeInTheDocument()

    await user.type(promptInput(), 'Describe it')
    await user.click(sendButton())

    await waitFor(() => expect(sentMessages()).toEqual([{
      role: 'user',
      content: [{ type: 'text', text: 'Describe it' }, imagePart('NEW')],
    }]))
    expect(screen.queryByAltText('stale.png')).not.toBeInTheDocument()
  })

  it('does not hold up the next message for an image loading in a cleared chat', async () => {
    decode.mockReturnValueOnce(deferred<void>().promise)
    const { user, sentMessages } = await renderReady()

    await user.upload(fileInput('image'), png('stale.png'))
    await waitFor(() => expect(decode).toHaveBeenCalledOnce())
    await user.click(screen.getByRole('button', { name: 'Clear Chat' }))
    await user.type(promptInput(), 'Hello')
    await user.click(sendButton())

    await waitFor(() => expect(sentMessages()).toEqual([{ role: 'user', content: 'Hello' }]))
  })

  it('stays silent about an image that fails to load after its chat was cleared', async () => {
    const stale = deferred<void>()
    decode.mockReturnValueOnce(stale.promise)
    const { user } = await renderReady()

    await user.upload(fileInput('image'), png('stale.png'))
    await waitFor(() => expect(decode).toHaveBeenCalledOnce())
    await user.click(screen.getByRole('button', { name: 'Clear Chat' }))
    await act(async () => stale.reject(new DOMException('The source image cannot be decoded.', 'EncodingError')))

    expect(screen.queryByText('Failed to attach image')).not.toBeInTheDocument()
    expect(screen.getByText('Chat cleared')).toBeInTheDocument()
  })

  it('reports a pasted image when the selected model takes no attachments', async () => {
    await renderReady()
    await selectModel(IMAGE_MODEL)

    fireEvent.paste(promptInput(), { clipboardData: { files: [png()] } })

    expect(await screen.findByText('Attachments are not supported')).toBeInTheDocument()
    expect(screen.queryByText('Image attached')).not.toBeInTheDocument()
    expect(screen.queryByAltText('cat.png')).not.toBeInTheDocument()
  })

  it('keeps an attachment visible and refuses to drop it after switching to an image generation model', async () => {
    const { user, generate } = await renderReady()
    await user.upload(fileInput('image'), png())
    expect(await screen.findByAltText('cat.png')).toBeInTheDocument()

    await selectModel(IMAGE_MODEL)
    await user.type(promptInput(), 'A chair')
    await user.click(sendButton())

    expect(await screen.findByText('Attachments are not supported')).toBeInTheDocument()
    expect(generate).not.toHaveBeenCalled()
    expect(promptInput()).toHaveValue('A chair')
    expect(screen.getByAltText('cat.png')).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Remove cat.png' }))
    await user.click(sendButton())

    await waitFor(() => expect(generate).toHaveBeenCalledOnce())
  })

  it('lets the user remove an attached audio file', async () => {
    const { user } = await renderReady()
    await user.upload(fileInput('audio'), new File(['WAV'], 'voice.wav', { type: 'audio/wav' }))
    expect(await screen.findByText('Audio attached')).toBeInTheDocument()

    await user.click(screen.getByRole('button', { name: 'Remove voice.wav' }))

    expect(screen.queryByRole('button', { name: 'Remove voice.wav' })).not.toBeInTheDocument()
    expect(sendButton()).toBeDisabled()
  })
})

// Load Test sends the prompt text only, so a chat draft that holds an
// attachment must stop it instead of losing the attachment (Issue #1055).
describe('Load Balancer Playground load test with a chat draft', () => {
  const loadTestPrompt = () => screen.getByPlaceholderText('Prompt used for each load test request...')
  const modeButton = (name: 'Chat' | 'Load Test') => screen.getByRole('button', { name })
  const startButton = () => screen.getByRole('button', { name: 'Start Load Test' })

  beforeEach(() => {
    decode.mockReset().mockResolvedValue(undefined)
    Object.defineProperty(HTMLImageElement.prototype, 'decode', { configurable: true, value: decode })
  })

  afterEach(() => {
    Reflect.deleteProperty(HTMLImageElement.prototype, 'decode')
  })

  async function renderReady() {
    const api = stubLoadBalancerApi()
    const loadTest = vi.spyOn(chatApi, 'completeLoadTest').mockResolvedValue(null)
    await waitFor(() => expect(screen.getByRole('combobox')).toHaveTextContent(CHAT_MODEL))
    return { ...api, loadTest, user: userEvent.setup() }
  }

  it('refuses to start while the draft holds an image, and keeps the draft', async () => {
    const { user, loadTest, sentMessages } = await renderReady()
    await user.upload(fileInput('image'), png())
    expect(await screen.findByAltText('cat.png')).toBeInTheDocument()
    await user.type(promptInput(), 'Describe it')

    await user.click(modeButton('Load Test'))
    await user.click(startButton())

    expect(await screen.findByText('Attachments are not supported')).toBeInTheDocument()
    expect(notifications().getByText(/Load Test sends text only/)).toBeInTheDocument()
    expect(loadTest).not.toHaveBeenCalled()
    expect(loadTestPrompt()).toHaveValue('Describe it')
    expect(screen.getByAltText('cat.png')).toBeInTheDocument()

    await user.click(modeButton('Chat'))
    await user.click(sendButton())

    await waitFor(() => expect(sentMessages()).toEqual([{
      role: 'user',
      content: [{ type: 'text', text: 'Describe it' }, imagePart('PNG')],
    }]))
  })

  it('refuses to start while a selected image is still loading', async () => {
    const decoding = deferred<void>()
    decode.mockReturnValue(decoding.promise)
    const { user, loadTest } = await renderReady()
    await user.upload(fileInput('image'), png())
    await waitFor(() => expect(decode).toHaveBeenCalled())

    await user.click(modeButton('Load Test'))
    await user.click(startButton())

    expect(await screen.findByText('Attachments are not supported')).toBeInTheDocument()
    expect(loadTest).not.toHaveBeenCalled()

    await act(async () => decoding.resolve())
    expect(await screen.findByAltText('cat.png')).toBeInTheDocument()
  })

  it('starts with the prompt text once the attachment is removed', async () => {
    const { user, loadTest } = await renderReady()
    await user.upload(fileInput('image'), png())
    expect(await screen.findByAltText('cat.png')).toBeInTheDocument()
    await user.type(promptInput(), 'ping')

    await user.click(modeButton('Load Test'))
    await user.clear(screen.getByLabelText('Requests'))
    await user.type(screen.getByLabelText('Requests'), '1')
    await user.click(screen.getByRole('button', { name: 'Remove cat.png' }))
    await user.click(startButton())

    expect(await screen.findByText('Load test finished. requests=1, success=1, error=0')).toBeInTheDocument()
    expect(loadTest).toHaveBeenCalledExactlyOnceWith(
      expect.objectContaining({ messages: [{ role: 'user', content: 'ping' }] }),
      expect.any(AbortSignal),
    )
  })
})
