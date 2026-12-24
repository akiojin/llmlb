import { afterEach, describe, expect, it, vi } from 'vitest'

import { chatApi } from './chat'
import { endpointsApi } from './endpoints'
import type { AssistantTextParts } from '../reasoning'

// Issue #1069: 2 つの Playground が使うストリーミング応答の読み取り

const request = { model: 'm', messages: [{ role: 'user' as const, content: 'hi' }], stream: true }
const delta = (content: string) => JSON.stringify({ choices: [{ delta: { content } }] })

function mockStream(chunks: Uint8Array[]) {
  const body = new ReadableStream<Uint8Array>({
    start(controller) {
      chunks.forEach((chunk) => controller.enqueue(chunk))
      controller.close()
    },
  })
  vi.stubGlobal('fetch', vi.fn().mockResolvedValue(new Response(body, { status: 200 })))
}

const clients = [
  ['chatApi.complete', (onDelta: (parts: AssistantTextParts) => void) => chatApi.complete(request, onDelta)],
  [
    'endpointsApi.chatCompletions',
    (onDelta: (parts: AssistantTextParts) => void) =>
      endpointsApi.chatCompletions('endpoint-1', request, onDelta),
  ],
] as const

describe.each(clients)('%s streaming', (_name, send) => {
  afterEach(() => vi.unstubAllGlobals())

  async function receive(...chunks: (string | Uint8Array)[]) {
    const encoder = new TextEncoder()
    mockStream(chunks.map((chunk) => (typeof chunk === 'string' ? encoder.encode(chunk) : chunk)))
    const received: AssistantTextParts[] = []
    await send((parts) => received.push(parts))
    return received
  }
  const contents = (parts: AssistantTextParts[]) => parts.map((part) => part.content)

  it('reads data fields with and without a space after the colon', async () => {
    const received = await receive(`data: ${delta('a')}\n\n`, `data:${delta('b')}\n\n`, 'data:[DONE]\n\n')
    expect(contents(received)).toEqual(['a', 'b'])
  })

  it('keeps multibyte text at every split position', async () => {
    const bytes = new TextEncoder().encode(`data: ${delta('日本語👍')}\n\n`)
    for (let i = 1; i < bytes.length; i++) {
      expect(contents(await receive(bytes.slice(0, i), bytes.slice(i)))).toEqual(['日本語👍'])
    }
  })

  it.each(['\n\n', '\n', ''])('keeps the last event when the stream ends with %j', async (ending) => {
    const received = await receive(`data: ${delta('a')}\n\ndata: ${delta('last')}${ending}`)
    expect(contents(received)).toEqual(['a', 'last'])
  })

  it('reads consecutive data lines without a blank line as separate chunks', async () => {
    const received = await receive(`data: ${delta('a')}\ndata: ${delta('b')}\n\n`)
    expect(contents(received)).toEqual(['a', 'b'])
  })

  it('ignores comments, unknown fields and malformed JSON', async () => {
    const received = await receive(
      `: keep-alive\n\nevent: message\r\ndata: ${delta('a')}\r\n\r\ndata: {broken\n\ndata: ${delta('b')}\n\ndata: [DONE]\n\n`
    )
    expect(contents(received)).toEqual(['a', 'b'])
  })

  it('separates reasoning from the answer', async () => {
    const received = await receive(
      `data: ${JSON.stringify({ choices: [{ delta: { reasoning_content: 'why' } }] })}\n\n`
    )
    expect(received).toEqual([{ content: '', reasoning: 'why' }])
  })
})
