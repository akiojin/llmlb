import { useLayoutEffect, useRef } from 'react'
import { cleanupManualCopyBuffer } from '@/lib/utils'

/** Invalidate pending clipboard fallbacks when the displayed credential changes or closes. */
export function useCredentialCopy(credential: string | null) {
  const controller = useRef<AbortController | null>(null)
  useLayoutEffect(() => {
    if (!credential) return
    return () => {
      controller.current?.abort()
      controller.current = null
      cleanupManualCopyBuffer()
    }
  }, [credential])

  return () => {
    controller.current?.abort()
    controller.current = new AbortController()
    return controller.current.signal
  }
}
