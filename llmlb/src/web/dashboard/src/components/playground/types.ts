import {
  ApiError,
  type ChatMessage,
  type GeneratedImage,
  type ModelCapabilities,
} from '@/lib/api'

export const MAX_ATTACHMENT_BYTES = 4 * 1024 * 1024

/** 1 メッセージの入力文字数上限（過大入力を送信前に弾く） */
export const MAX_INPUT_CHARS = 100_000

export interface MessageAttachment {
  type: 'image' | 'audio'
  name: string
  data: string
  mimeType: string
  /**
   * 添付の出自。'generated' は画像生成の結果（表示専用）で、チャット送信用の
   * 履歴には含めない（Issue #1008）。未指定はユーザーのアップロード扱い。
   */
  origin?: 'upload' | 'generated'
}

export interface Message {
  role: 'user' | 'assistant' | 'system'
  content: string
  /** 思考過程（reasoning）。アシスタント応答でモデルが返した場合のみ。折りたたみ表示する。 */
  reasoning?: string
  attachments?: MessageAttachment[]
}

export function getErrorMessage(error: number | ApiError): string {
  const status = typeof error === 'number' ? error : error.status

  if (error instanceof ApiError) {
    switch (error.errorType) {
      case 'model_loading':
        return (
          error.message ||
          'Model is still loading on the Ollama endpoint. Retry after the initial load finishes or increase the endpoint timeout.'
        )
      case 'timeout':
        return error.message || 'Request timed out.'
      case 'connection_error':
        return error.message || 'Failed to connect to the upstream endpoint.'
      case 'endpoint_request_error':
        return error.message || 'Failed to proxy the request to the upstream endpoint.'
      default:
        if (error.message && error.message !== `${error.status} ${error.statusText}`) {
          return error.message
        }
    }
  }

  switch (status) {
    case 401:
      return 'Session expired. Please sign in again.'
    case 403:
      return 'Access denied to this resource.'
    case 404:
      return 'API endpoint not found.'
    case 429:
      return 'Rate limited. Please reduce request volume.'
    case 503:
      return 'No available endpoints. Please check endpoint status.'
    case 504:
      return 'Request timed out.'
    default:
      return `Server error occurred (HTTP ${status})`
  }
}

export function transformMessage(msg: Message): ChatMessage {
  // 生成画像（origin: 'generated'）は表示専用であり、送信用履歴には含めない。
  // 含めたままテキストモデルへ送ると画像入力非対応のモデルで互換性エラーに
  // なる（Issue #1008）。
  const sendableAttachments = msg.attachments?.filter((att) => att.origin !== 'generated')
  if (!sendableAttachments || sendableAttachments.length === 0) {
    return { role: msg.role, content: msg.content }
  }

  const content: Array<unknown> = []
  if (msg.content.trim()) {
    content.push({ type: 'text', text: msg.content })
  }

  sendableAttachments.forEach((att) => {
    if (att.type === 'image') {
      content.push({ type: 'image_url', image_url: { url: att.data } })
      return
    }

    const audioData = att.data.startsWith('data:') ? att.data.split(',')[1] : att.data
    content.push({ type: 'input_audio', input_audio: { data: audioData, format: 'wav' } })
  })

  return { role: msg.role, content }
}

/**
 * SPEC #1003: 画像生成専用モデルかどうか（LB Playground のモデル用）。
 * capabilities は Azure 形式の boolean object。chat_completion も持つモデルは
 * 従来どおり chat として扱い、画像生成のみのモデルだけを画像生成モードにする。
 */
export function isImageGenerationOnlyModel(capabilities?: ModelCapabilities | null): boolean {
  return capabilities?.image_generation === true && capabilities?.chat_completion !== true
}

/**
 * SPEC #1003: 画像生成専用モデルかどうか（Endpoint Playground のモデル用）。
 * capabilities は正規化済みの capability 名（"chat" / "image_generation" 等）の配列。
 */
export function isImageGenerationOnlyCapabilityNames(capabilities?: string[] | null): boolean {
  if (!capabilities) return false
  const hasImageGeneration = capabilities.includes('image_generation')
  const hasChat = capabilities.includes('chat') || capabilities.includes('chat_completion')
  return hasImageGeneration && !hasChat
}

/**
 * SPEC #1003: 画像生成レスポンスの data[] を、アシスタントメッセージ内の
 * 画像表示（既存の添付グリッド）で使う添付へ変換する。url / b64_json の
 * 両形式に対応し、複数枚をそのまま保持する。
 */
export function generatedImageAttachments(images?: GeneratedImage[]): MessageAttachment[] {
  if (!images) return []
  const attachments: MessageAttachment[] = []
  images.forEach((image, index) => {
    if (image.url) {
      attachments.push({
        type: 'image',
        name: `generated-image-${index + 1}`,
        data: image.url,
        mimeType: 'image/png',
        origin: 'generated',
      })
    } else if (image.b64_json) {
      attachments.push({
        type: 'image',
        name: `generated-image-${index + 1}`,
        data: `data:image/png;base64,${image.b64_json}`,
        mimeType: 'image/png',
        origin: 'generated',
      })
    }
  })
  return attachments
}

export function extractMediaFromContent(content: string) {
  const imageUrlRegex = /(data:image\/[^;]+;base64,[^\s"'<>]+|https?:\/\/[^\s"'<>]+\.(png|jpg|jpeg|gif|webp))/gi
  const audioUrlRegex = /(data:audio\/[^;]+;base64,[^\s"'<>]+|https?:\/\/[^\s"'<>]+\.(mp3|wav|ogg|m4a))/gi

  const imageMatches = content.match(imageUrlRegex) || []
  const audioMatches = content.match(audioUrlRegex) || []

  return { imageMatches, audioMatches }
}
