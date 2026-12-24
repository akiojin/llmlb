import { createParser } from 'eventsource-parser'

import { splitAssistantDelta, type AssistantTextParts } from '../reasoning'

/** チャット補完のストリーミング応答（SSE）を読み、本文と思考過程の差分を順に渡す。 */
export async function readChatStream(
  response: Response,
  onDelta: (delta: AssistantTextParts) => void
): Promise<void> {
  const reader = response.body?.getReader()
  if (!reader) throw new Error('No response body')

  const parser = createParser({
    onEvent: ({ data }) => {
      // 空行を挟まずに data: を続ける上流では、複数のチャンクが改行でつながって届く
      for (const line of data.split('\n')) {
        if (line === '[DONE]') continue
        try {
          const delta = splitAssistantDelta(JSON.parse(line))
          if (delta.content || delta.reasoning) {
            onDelta(delta)
          }
        } catch {
          // Ignore parse errors
        }
      }
    },
  })

  const decoder = new TextDecoder()
  while (true) {
    const { done, value } = await reader.read()
    if (done) break
    parser.feed(decoder.decode(value, { stream: true }))
  }
  // パーサーは空行で終わらない最後のイベントを渡さないため、空行を補う
  parser.feed('\n\n')
}
