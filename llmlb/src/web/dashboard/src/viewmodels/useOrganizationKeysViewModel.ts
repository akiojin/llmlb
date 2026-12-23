import { useState } from 'react'
import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { apiKeysApi } from '@/lib/api'
import { ApiError } from '@/lib/api/client'
import { organizationsApi, type Org } from '@/lib/api/organizations'
import { queryKeys } from '@/lib/queryKeys'
import { toast } from '@/hooks/use-toast'
import { toApiKeyRow, type ApiKeyRow } from './apiKeyRows'

const isStoppable = (key: ApiKeyRow) => key.kind === 'shared' && key.state === 'active'

/** The active organizations that this account administers now. */
export function useManagedOrganizationsViewModel(account: string, enabled: boolean) {
  const query = useQuery({
    queryKey: queryKeys.managedOrganizations(account), enabled, gcTime: 0, retry: false, refetchInterval: 30000,
    queryFn: async ({ signal }) => (await organizationsApi.mine(signal)).memberships
      .filter(org => org.state === 'active' && org.role === 'admin'),
  })
  return {
    organizations: enabled && !query.isError ? query.data ?? [] : [],
    isLoading: query.isLoading, isError: query.isError, refetch: query.refetch,
  }
}

export interface OrganizationKeysViewModel {
  organizations: Org[]
  organization: Org | undefined
  select: (id: string) => void
  keys: ApiKeyRow[] | undefined
  isLoading: boolean
  isError: boolean
  refresh: () => void
  isStoppable: (key: ApiKeyRow) => boolean
  stopKey: ApiKeyRow | undefined
  askStop: (key: ApiKeyRow | null) => void
  isStopping: boolean
  handleStop: () => void
}

/** Keys of one organization for its administrator. The server decides again on every request. */
export function useOrganizationKeysViewModel(account: string, active: boolean): OrganizationKeysViewModel {
  const queryClient = useQueryClient()
  const [selected, setSelected] = useState('')
  const [target, setTarget] = useState<{ organization: string; id: string } | null>(null)
  const managed = useManagedOrganizationsViewModel(account, active)
  const organization = managed.organizations.find(org => org.id === selected) ?? managed.organizations[0]
  const queryKey = queryKeys.organizationApiKeys(account, organization?.id)
  const list = useQuery({
    queryKey, enabled: active && !!organization, gcTime: 0, retry: false, refetchInterval: 15000,
    queryFn: ({ signal }) => apiKeysApi.listOrganization(organization!.id, signal),
  })
  // Never keep showing a list that this account can no longer read.
  const keys = organization && !list.isError ? list.data?.map(toApiKeyRow) : undefined
  // The question disappears with the organization, the access or the key it was about.
  const stopKey = target?.organization === organization?.id
    ? keys?.find(key => key.id === target?.id && isStoppable(key)) : undefined

  const refresh = () => Promise.all([managed.refetch(), queryClient.invalidateQueries({ queryKey })])
  const stop = useMutation({
    mutationFn: ({ organization, id }: { organization: string; id: string }) => apiKeysApi.stop(organization, id),
    onSuccess: () => { toast({ title: 'API key stopped' }) },
    onError: error => {
      const status = error instanceof ApiError ? error.status : 0
      toast({
        title: 'Failed to stop API key',
        description: status === 403 || status === 404 ? 'You can no longer manage this key.'
          : status === 409 ? 'This key is no longer active.'
            : 'The key was not changed. Try again.',
        variant: 'destructive',
      })
    },
    onSettled: async () => {
      await refresh()
      setTarget(null)
    },
  })

  return {
    organizations: managed.organizations, organization,
    select: id => { setSelected(id); setTarget(null) },
    keys, isLoading: managed.isLoading || list.isLoading, isError: managed.isError || list.isError,
    refresh: () => { void refresh() },
    isStoppable, stopKey,
    askStop: key => setTarget(key && organization ? { organization: organization.id, id: key.id } : null),
    isStopping: stop.isPending,
    handleStop: () => { if (stopKey && organization) stop.mutate({ organization: organization.id, id: stopKey.id }) },
  }
}
