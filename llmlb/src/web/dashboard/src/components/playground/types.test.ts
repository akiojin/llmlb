import { describe, expect, it } from 'vitest'
import { generatedImageAttachments, transformMessage, type Message } from './types'

// Issue #1008: 画像生成で得た画像は表示専用の添付であり、ユーザーが
// アップロードした画像とは出自が異なる。テキストモデルへ切り替えて
// チャットを続けたとき、生成画像が送信用履歴へ混入して互換性エラーに
// なるのを防ぐため、transformMessage は生成画像を履歴から除外する。
describe('playground generated image separation (Issue #1008)', () => {
  it('generatedImageAttachments marks attachments as generated', () => {
    const attachments = generatedImageAttachments([
      { url: 'http://images.example.com/a.png' },
    ])
    expect(attachments).toHaveLength(1)
    expect(attachments[0].origin).toBe('generated')
  })

  it('transformMessage excludes generated images from chat history', () => {
    const message: Message = {
      role: 'assistant',
      content: '',
      attachments: generatedImageAttachments([
        { url: 'http://images.example.com/a.png' },
      ]),
    }
    const transformed = transformMessage(message)
    expect(transformed.content).toBe('')
  })

  it('transformMessage drops generated images but keeps the message text', () => {
    const message: Message = {
      role: 'assistant',
      content: 'here you go',
      attachments: generatedImageAttachments([{ b64_json: 'AAAA' }]),
    }
    const transformed = transformMessage(message)
    expect(transformed.content).toBe('here you go')
  })

  it('transformMessage keeps user-uploaded images as image_url parts', () => {
    const message: Message = {
      role: 'user',
      content: 'look at this',
      attachments: [
        {
          type: 'image',
          name: 'photo.png',
          data: 'data:image/png;base64,AAAA',
          mimeType: 'image/png',
        },
      ],
    }
    const transformed = transformMessage(message)
    expect(transformed.content).toEqual([
      { type: 'text', text: 'look at this' },
      { type: 'image_url', image_url: { url: 'data:image/png;base64,AAAA' } },
    ])
  })
})
