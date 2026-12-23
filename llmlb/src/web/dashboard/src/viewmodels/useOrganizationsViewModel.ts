import { useState } from 'react'
import { useQuery } from '@tanstack/react-query'
import { organizationsApi, root } from '@/lib/api/organizations'
import { usersApi } from '@/lib/api/users'
import { ApiError } from '@/lib/api/client'

function message(error: unknown) {
  if (error instanceof ApiError) {
    if (error.status === 409) return 'Conflict. Check the name, membership, invitation limit and last administrator.'
    if (error.status === 404 || error.status === 403) return 'This resource is no longer available to you.'
    if (error.status === 400 || error.status === 422) return 'Check the name, email and selected accounts.'
  }
  return 'Could not complete this request. Refresh to check the current state.'
}

export function useOrganizationsViewModel(admin: boolean, account: string, active: boolean) {
  const [selected, select] = useState('')
  const [archived, showArchived] = useState(false)
  const [direct, setDirect] = useState(false)
  const [password, setPassword] = useState('')
  const [busy, setBusy] = useState(false)
  const [notice, setNotice] = useState('')
  const [failure, setFailure] = useState('')

  const scope = ['organizations', account, admin]
  const directory = useQuery({
    queryKey: scope, enabled: active, gcTime: 0, retry: false, refetchInterval: 30000,
    queryFn: async ({ signal }) => {
      const personal = await organizationsApi.mine(signal)
      const all = admin ? (await organizationsApi.list(signal)).organizations : personal.memberships
      return { all, invitations: personal.invitations }
    },
  })
  const users = useQuery({ queryKey: [...scope, 'users'], enabled: active && admin, gcTime: 0, queryFn: usersApi.list })
  const options = directory.data?.all.filter(o => archived || o.state !== 'archived') ?? []
  const org = options.find(o => o.id === selected) ?? options[0]
  const base = root + '/' + org?.id
  const manage = admin || org?.role === 'admin'
  const roster = useQuery({
    queryKey: [...scope, 'roster', org?.id], enabled: active && manage && org?.state === 'active',
    gcTime: 0, retry: false, refetchInterval: 15000,
    queryFn: ({ signal }) => organizationsApi.members(org!.id, signal),
  })
  function switchTo(id: string) {
    select(id)

    setFailure('')
    setNotice('')
  }
  async function run(path: string, method: string, body: unknown, success: string) {
    if (busy) return
    setBusy(true)
    setFailure('')
    setNotice('')
    try {
      const result = await organizationsApi.update(path, method, body)
      if (result.organization) {
        select(result.organization.id)
        setPassword(result.initial_passwords?.[0]?.generated_password ?? '')
        void users.refetch()
      }

      setNotice(success)
    } catch (error) {
      setFailure(message(error))
    } finally {
      await directory.refetch()
      if (manage && org?.state === 'active' && !path.endsWith('/archive')) await roster.refetch()
      setBusy(false)
    }
  }
  return { archived, showArchived, direct, setDirect, password, setPassword, busy, notice, failure, setFailure, directory, users, options, org, base, manage, roster, switchTo, run }
}
