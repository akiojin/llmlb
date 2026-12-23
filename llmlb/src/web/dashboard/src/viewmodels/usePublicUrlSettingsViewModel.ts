import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { publicUrlApi } from '@/lib/api'
import { queryKeys } from '@/lib/queryKeys'
import { toast } from '@/hooks/use-toast'

const QUERY_KEY = queryKeys.publicUrl()

export function usePublicUrlSettingsViewModel() {
  const queryClient = useQueryClient()
  // `null` while unedited, so the field keeps following the stored value.
  const [draft, setDraft] = useState<string | null>(null)
  const { data, error, refetch } = useQuery({ queryKey: QUERY_KEY, queryFn: () => publicUrlApi.get() })

  const save = useMutation({
    mutationFn: (value: string | null) => publicUrlApi.update(value),
    onSuccess: async (saved) => {
      // A refresh that started before the save would bring the old value back.
      await queryClient.cancelQueries({ queryKey: QUERY_KEY })
      queryClient.setQueryData(QUERY_KEY, saved)
      setDraft(null)
      toast({ title: 'Public URL saved' })
    },
  })

  const stored = data?.public_url ?? ''
  const value = draft ?? stored
  const reason = data?.password_reset.reason

  return {
    isLoaded: data !== undefined,
    loadError: data ? null : error,
    refetch,
    value,
    status: reason
      ? `Reset links are not mailed: ${reason}`
      : 'Reset links are mailed to the sign-in address.',
    lastError: data?.last_error ?? null,
    saveError: save.error?.message ?? null,
    isSaving: save.isPending,
    canSave: data !== undefined && value.trim() !== stored && !save.isPending,
    edit: (next: string) => {
      setDraft(next)
      save.reset()
    },
    handleSave: () => save.mutate(value.trim() || null),
  }
}
