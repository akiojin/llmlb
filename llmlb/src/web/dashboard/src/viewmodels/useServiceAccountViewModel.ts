import { useState } from 'react'
import { useMutation, useQuery } from '@tanstack/react-query'
import { usersApi } from '@/lib/api'
import { organizationsApi, type Org } from '@/lib/api/organizations'
import { queryKeys } from '@/lib/queryKeys'
import { toast } from '@/hooks/use-toast'

export interface ServiceAccountViewModel {
  open: boolean
  setOpen: (open: boolean) => void
  name: string
  setName: (name: string) => void
  organizations: Org[]
  organizationsFailed: boolean
  selected: string[]
  toggle: (id: string, checked: boolean) => void
  canCreate: boolean
  isCreating: boolean
  handleCreate: () => void
}

/** Creation of an account that only uses API keys. */
export function useServiceAccountViewModel(active: boolean, onCreated: () => void): ServiceAccountViewModel {
  const [requested, setRequested] = useState(false)
  const [name, setName] = useState('')
  const [selected, setSelected] = useState<string[]>([])
  const open = active && requested
  const organizations = useQuery({
    queryKey: queryKeys.organizationChoices(), enabled: open, gcTime: 0,
    queryFn: ({ signal }) => organizationsApi.list(signal),
  })
  const setOpen = (next: boolean) => {
    setName('')
    setSelected([])
    setRequested(next)
  }
  const [wasActive, setWasActive] = useState(active)
  if (wasActive !== active) {
    setWasActive(active)
    if (!active) setOpen(false)
  }
  const create = useMutation({
    mutationFn: usersApi.createService,
    onSuccess: () => {
      onCreated()
      setOpen(false)
      toast({ title: 'Service account created' })
    },
    onError: error => {
      toast({
        title: 'Failed to create service account',
        description: error instanceof Error ? error.message : 'Unknown error',
        variant: 'destructive',
      })
    },
  })
  return {
    open, setOpen, name, setName, selected,
    organizations: organizations.data?.organizations.filter(org => org.state === 'active') ?? [],
    organizationsFailed: organizations.isError,
    toggle: (id, checked) => setSelected(prev => checked ? [...prev.filter(o => o !== id), id] : prev.filter(o => o !== id)),
    canCreate: !!name.trim() && selected.length > 0 && !create.isPending,
    isCreating: create.isPending,
    handleCreate: () => create.mutate({ name: name.trim(), organization_ids: selected }),
  }
}
