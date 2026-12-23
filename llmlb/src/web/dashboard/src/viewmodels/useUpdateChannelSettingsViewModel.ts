import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { systemApi, type UpdateChannel } from '@/lib/api/system'
import { queryKeys } from '@/lib/queryKeys'
import { toast } from '@/hooks/use-toast'

const QUERY_KEY = queryKeys.updateChannel()

export function useUpdateChannelSettingsViewModel() {
  const queryClient = useQueryClient()
  // `null` while unedited, so the choice keeps following the saved channel.
  const [draft, setDraft] = useState<UpdateChannel | null>(null)
  const { data, error, refetch } = useQuery({ queryKey: QUERY_KEY, queryFn: systemApi.getUpdateChannel })

  const save = useMutation({
    mutationFn: (channel: UpdateChannel) => systemApi.setUpdateChannel(channel),
    onSuccess: async ({ channel }) => {
      // A refresh that started before the save would bring the old channel back.
      await queryClient.cancelQueries({ queryKey: QUERY_KEY })
      queryClient.setQueryData(QUERY_KEY, { channel })
      setDraft(null)
      toast({ title: 'Update channel saved' })
      // The switch discarded the previous update and checked again.
      await queryClient.invalidateQueries({ queryKey: queryKeys.systemInfo() })
    },
  })

  const channel = draft ?? data?.channel

  return {
    channel,
    loadError: data ? null : error,
    refetch,
    saveError: save.error?.message ?? null,
    isSaving: save.isPending,
    canSave: data !== undefined && channel !== data.channel && !save.isPending,
    choose: (next: UpdateChannel) => {
      setDraft(next)
      save.reset()
    },
    handleSave: () => {
      if (channel) save.mutate(channel)
    },
  }
}
