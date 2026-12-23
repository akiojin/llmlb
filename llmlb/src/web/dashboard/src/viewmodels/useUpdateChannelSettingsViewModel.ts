import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { systemApi, type SystemInfo, type UpdateChannel, type UpdateState } from '@/lib/api/system'
import { queryKeys } from '@/lib/queryKeys'
import { toast } from '@/hooks/use-toast'

const QUERY_KEY = queryKeys.updateChannel()
const SYSTEM_INFO_QUERY_KEY = queryKeys.systemInfo()

function isSameCandidate(a: UpdateState, b: UpdateState) {
  return a.state === 'available' && b.state === 'available' && a.latest === b.latest
}

export function useUpdateChannelSettingsViewModel() {
  const queryClient = useQueryClient()
  // `null` while unedited, so the choice keeps following the saved channel.
  const [draft, setDraft] = useState<UpdateChannel | null>(null)
  const { data, error, refetch } = useQuery({ queryKey: QUERY_KEY, queryFn: systemApi.getUpdateChannel })

  const save = useMutation({
    mutationFn: (channel: UpdateChannel) => systemApi.setUpdateChannel(channel),
    onSuccess: async ({ channel, update }) => {
      // A refresh that started before the save would bring the old channel or candidate back.
      await Promise.all([QUERY_KEY, SYSTEM_INFO_QUERY_KEY].map(queryKey => queryClient.cancelQueries({ queryKey })))
      queryClient.setQueryData(QUERY_KEY, { channel })
      // Drops the discarded candidate even if the refresh below fails. If the candidate is the same,
      // what was fetched may be newer than this answer.
      queryClient.setQueryData<SystemInfo>(SYSTEM_INFO_QUERY_KEY, (current) =>
        current && !isSameCandidate(current.update, update) ? { ...current, update } : current)
      setDraft(null)
      toast({ title: 'Update channel saved' })
      await queryClient.invalidateQueries({ queryKey: SYSTEM_INFO_QUERY_KEY })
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
