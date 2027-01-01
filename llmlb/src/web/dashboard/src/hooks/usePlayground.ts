import { useState, useEffect, useRef, useCallback } from 'react'
import {
  copyToClipboard,
  selectTextForManualCopy,
  cleanupManualCopyBuffer,
} from '@/lib/utils'
import { toast } from '@/hooks/use-toast'
import type { Message, MessageAttachment } from '@/components/playground/types'
import { MAX_ATTACHMENT_BYTES } from '@/components/playground/types'

export interface UsePlaygroundOptions {
  onResetExtra?: () => void
}

function readAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(reader.result as string)
    reader.onerror = () => reject(reader.error)
    reader.readAsDataURL(file)
  })
}

/**
 * ブラウザが復号できない画像（HEIC・空・破損など）は、プレビューも送信も成立しない。
 * 添付済みとして扱う前にここで弾く（Issue #1055）。
 */
async function assertDisplayableImage(dataUrl: string): Promise<void> {
  const image = new Image()
  image.src = dataUrl
  await image.decode()
}

function notifyAttachmentsUnsupported(
  description = 'The current model or mode only accepts text. Remove the attachments or switch to a chat model.'
) {
  toast({ title: 'Attachments are not supported', description, variant: 'destructive' })
}

export function usePlayground(options: UsePlaygroundOptions = {}) {
  const [messages, setMessages] = useState<Message[]>([])
  const [input, setInput] = useState('')
  const [isStreaming, setIsStreaming] = useState(false)
  const [settingsOpen, setSettingsOpen] = useState(false)
  const [curlOpen, setCurlOpen] = useState(false)
  const [copied, setCopied] = useState(false)
  const [attachments, setAttachments] = useState<MessageAttachment[]>([])
  const [pendingAttachments, setPendingAttachments] = useState(0)

  const [selectedModel, setSelectedModel] = useState('')
  const [systemPrompt, setSystemPrompt] = useState('')
  const [streamEnabled, setStreamEnabled] = useState(true)
  const [temperature, setTemperature] = useState(0.7)
  const [maxTokens, setMaxTokens] = useState(16384)
  const [useMaxContext, setUseMaxContext] = useState(false)

  const messagesEndRef = useRef<HTMLDivElement>(null)
  const abortControllerRef = useRef<AbortController | null>(null)
  const inputRef = useRef<HTMLTextAreaElement>(null)
  const imageInputRef = useRef<HTMLInputElement>(null)
  const audioInputRef = useRef<HTMLInputElement>(null)
  // Clear Chat のたびに進む会話の世代。消した会話で始めた添付の読み込みは、
  // 終わっても次の会話へ持ち込まない（Issue #1055）。
  const conversationRef = useRef(0)

  useEffect(() => {
    messagesEndRef.current?.scrollIntoView({ behavior: 'smooth' })
  }, [messages])

  useEffect(() => {
    if (!curlOpen) {
      cleanupManualCopyBuffer()
    }
  }, [curlOpen])

  const resetChat = useCallback(() => {
    conversationRef.current += 1
    setMessages([])
    setAttachments([])
    setPendingAttachments(0)
    options.onResetExtra?.()
    toast({ title: 'Chat cleared' })
  }, [options])

  const handleFileAttachment = useCallback(async (file: File, type: 'image' | 'audio') => {
    if (!file) return

    if (file.size > MAX_ATTACHMENT_BYTES) {
      toast({
        title: 'File too large',
        description: 'Maximum size is 4MB',
        variant: 'destructive',
      })
      return
    }

    const conversation = conversationRef.current
    const isCurrentConversation = () => conversationRef.current === conversation

    setPendingAttachments((count) => count + 1)
    try {
      const data = await readAsDataUrl(file)
      if (type === 'image') await assertDisplayableImage(data)
      if (!isCurrentConversation()) return
      setAttachments((prev) => [...prev, { type, name: file.name, data, mimeType: file.type }])
      toast({ title: `${type === 'image' ? 'Image' : 'Audio'} attached` })
    } catch {
      if (!isCurrentConversation()) return
      toast({
        title: `Failed to attach ${type}`,
        description:
          type === 'image'
            ? `${file.name} could not be opened as an image. Try a PNG or JPEG file.`
            : `${file.name} could not be read.`,
        variant: 'destructive',
      })
    } finally {
      // 消した会話の読み込みは resetChat が数え終えている
      if (isCurrentConversation()) setPendingAttachments((count) => count - 1)
    }
  }, [])

  const removeAttachment = useCallback((index: number) => {
    setAttachments((prev) => prev.filter((_, i) => i !== index))
  }, [])

  const stopGeneration = useCallback(() => {
    abortControllerRef.current?.abort()
    setIsStreaming(false)
  }, [])

  const handleCopyCurl = useCallback(async (text: string) => {
    try {
      const { method } = await copyToClipboard(text)
      if (method !== 'manual') {
        setCopied(true)
        setTimeout(() => setCopied(false), 2000)
        toast({ title: 'Copied to clipboard' })
        return
      }

      setCopied(false)
      selectTextForManualCopy(text)
      toast({
        title: 'Auto copy unavailable',
        description: 'Press Ctrl+C to copy the selected value.',
      })
    } catch {
      toast({ title: 'Failed to copy', variant: 'destructive' })
    }
  }, [])

  const handlePaste = useCallback(
    (e: React.ClipboardEvent<HTMLTextAreaElement>, attachmentsSupported: boolean) => {
      const files = e.clipboardData?.files
      if (!files) return
      for (const file of Array.from(files)) {
        const type = file.type.startsWith('audio/')
          ? 'audio'
          : file.type.startsWith('image/')
            ? 'image'
            : null
        if (type && !attachmentsSupported) {
          notifyAttachmentsUnsupported()
          return
        }
        if (type) {
          void handleFileAttachment(file, type)
        }
      }
    },
    [handleFileAttachment]
  )

  return {
    messages,
    setMessages,
    input,
    setInput,
    isStreaming,
    setIsStreaming,
    settingsOpen,
    setSettingsOpen,
    curlOpen,
    setCurlOpen,
    copied,
    attachments,
    setAttachments,
    isAttaching: pendingAttachments > 0,
    notifyAttachmentsUnsupported,

    selectedModel,
    setSelectedModel,
    systemPrompt,
    setSystemPrompt,
    streamEnabled,
    setStreamEnabled,
    temperature,
    setTemperature,
    maxTokens,
    setMaxTokens,
    useMaxContext,
    setUseMaxContext,

    messagesEndRef,
    abortControllerRef,
    inputRef,
    imageInputRef,
    audioInputRef,

    resetChat,
    handleFileAttachment,
    removeAttachment,
    stopGeneration,
    handleCopyCurl,
    handlePaste,
  }
}
