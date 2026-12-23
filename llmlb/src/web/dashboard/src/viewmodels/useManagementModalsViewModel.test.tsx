import type { ReactNode } from 'react'
import { act, renderHook, waitFor } from '@testing-library/react'
import { focusManager, QueryClient, QueryClientProvider } from '@tanstack/react-query'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { apiKeysApi, registrationRequestsApi, usersApi, type ApiKey, type RegistrationRequest, type User } from '@/lib/api'
import { organizationsApi } from '@/lib/api/organizations'
import { queryKeys } from '@/lib/queryKeys'
import { invalidateDashboardSubscriptions } from '@/hooks/dashboardSubscriptions'
import { useApiKeyModalViewModel } from './useApiKeyModalViewModel'
import { useUserModalViewModel } from './useUserModalViewModel'

const { toast, auth } = vi.hoisted(() => ({
  toast: vi.fn(),
  auth: { role: 'admin' },
}))
vi.mock('@/hooks/use-toast', () => ({ toast }))
vi.mock('@/hooks/useAuth', () => ({ useAuth: () => ({ user: auth }) }))

const key: ApiKey = {
  id: 'key-A', name: 'existing', created_at: '2026-10-01T00:00:00Z',
  key_prefix: 'sk_prefix', permissions: ['openai.inference', 'openai.models.read'],
  kind: 'personal', user: { id: 'user-A', name: 'alice', service: false },
  organization: { id: 'org-A', name: 'East' }, issuer: { id: 'root', name: 'root' },
  expires_at: '2026-12-30T00:00:00Z', last_used_at: null, state: 'active',
}
const user: User = {
  id: 'user-A', username: 'alice', role: 'viewer', email: 'alice@example.com',
  created_at: '2026-10-01T00:00:00Z', service: false, disabled: false,
}
const registration: RegistrationRequest = {
  id: 'request-A', username: 'pending@example.com', created_at: '2026-10-01T00:00:00Z',
}

function setup(polling = false) {
  const client = new QueryClient({ defaultOptions: { queries: {
    retry: false, gcTime: Infinity,
    ...(polling ? { refetchInterval: 5000, refetchIntervalInBackground: true } : {}),
  } } })
  const wrapper = ({ children }: { children: ReactNode }) => (
    <QueryClientProvider client={client}>{children}</QueryClientProvider>
  )
  return { client, wrapper }
}

beforeEach(() => {
  vi.spyOn(registrationRequestsApi, 'list').mockResolvedValue([])
})

afterEach(() => {
  vi.useRealTimers()
  focusManager.setFocused(undefined)
  auth.role = 'admin'
})

describe('management modal ViewModels', () => {
  it('gates all acquisition by open without subscribing management caches to unrelated WS resources', async () => {
    const keys = vi.spyOn(apiKeysApi, 'list').mockResolvedValue([key])
    const users = vi.spyOn(usersApi, 'list').mockResolvedValue([user])
    const registrations = vi.spyOn(registrationRequestsApi, 'list').mockResolvedValue([registration])
    const { client, wrapper } = setup()
    const { result, rerender } = renderHook(({ open }) => ({
      keys: useApiKeyModalViewModel({ open, onOpenChange: vi.fn() }),
      users: useUserModalViewModel({ open, onOpenChange: vi.fn() }),
    }), { wrapper, initialProps: { open: false } })
    expect(keys).not.toHaveBeenCalled()
    expect(users).not.toHaveBeenCalled()
    expect(registrations).not.toHaveBeenCalled()
    rerender({ open: true })
    await waitFor(() => expect(result.current.users.registrations.requests).toHaveLength(1))
    expect(keys).toHaveBeenCalledTimes(1)
    expect(users).toHaveBeenCalledTimes(1)
    expect(registrations).toHaveBeenCalledTimes(1)
    const invalidate = vi.spyOn(client, 'invalidateQueries')
    for (const changed of ['endpoints', 'metrics', 'tps', 'system'] as const) {
      await act(() => invalidateDashboardSubscriptions(client, { changed, id: 'A' }))
    }
    expect(invalidate).not.toHaveBeenCalled()
  })

  it('inherits provider polling only for users/registrations and stops when closed; API keys ignore focus', async () => {
    vi.useFakeTimers()
    const keys = vi.spyOn(apiKeysApi, 'list').mockResolvedValue([])
    const users = vi.spyOn(usersApi, 'list').mockResolvedValue([])
    const registrations = vi.spyOn(registrationRequestsApi, 'list').mockResolvedValue([])
    const { wrapper } = setup(true)
    const { rerender, unmount } = renderHook(({ open }) => {
      useApiKeyModalViewModel({ open, onOpenChange: vi.fn() })
      useUserModalViewModel({ open, onOpenChange: vi.fn() })
    }, { wrapper, initialProps: { open: true } })
    await act(() => vi.advanceTimersByTimeAsync(1))
    await act(() => vi.advanceTimersByTimeAsync(10000))
    expect(keys).toHaveBeenCalledTimes(1)
    expect(users).toHaveBeenCalledTimes(3)
    expect(registrations).toHaveBeenCalledTimes(3)
    await act(async () => {
      focusManager.setFocused(false)
      focusManager.setFocused(true)
    })
    expect(keys).toHaveBeenCalledTimes(1)
    rerender({ open: false })
    const counts = [users.mock.calls.length, registrations.mock.calls.length]
    await act(() => vi.advanceTimersByTimeAsync(10000))
    expect([users.mock.calls.length, registrations.mock.calls.length]).toEqual(counts)
    unmount()
  })

  it('keeps an admin-created plaintext key out of cache, deduplicates the list and clears it on refresh/close', async () => {
    const list = vi.spyOn(apiKeysApi, 'list').mockResolvedValue([key])
    const response = { ...key, name: 'new', key_prefix: 'sk_new', key: 'sk_plaintext_once' }
    const create = vi.spyOn(apiKeysApi, 'create').mockResolvedValue(response)
    vi.spyOn(organizationsApi, 'list').mockResolvedValue({ organizations: [
      { id: 'org-A', name: 'East', state: 'active' }, { id: 'org-B', name: 'Old', state: 'archived' },
    ] })
    const member = { role: 'member' as const, service: false, disabled: false }
    vi.spyOn(organizationsApi, 'members').mockResolvedValue({ invitations: [], members: [
      { ...member, user_id: 'user-A', username: 'alice' },
      { ...member, user_id: 'user-S', username: 'batch', service: true },
      { ...member, user_id: 'user-D', username: 'left', disabled: true },
    ] })
    const onOpenChange = vi.fn()
    const { client, wrapper } = setup()
    const { result } = renderHook(() => useApiKeyModalViewModel({ open: true, onOpenChange }), { wrapper })
    await waitFor(() => expect(result.current.apiKeys).toHaveLength(1))
    act(() => result.current.handleOpenCreateDialog())
    expect(result.current.form).toMatchObject({ kind: 'personal', days: '90' })
    await waitFor(() => expect(result.current.organizations).toEqual([{ id: 'org-A', label: 'East' }]))
    act(() => {
      result.current.setField('name', ' new ')
      result.current.setField('kind', 'shared')
      result.current.setField('organizationId', 'org-A')
      result.current.setField('days', '365')
      result.current.handleTogglePermission('users.manage', true)
    })
    // Disabled members cannot use a key.
    await waitFor(() => expect(result.current.accounts).toEqual([
      { id: 'user-A', label: 'alice' }, { id: 'user-S', label: 'batch (service account)' },
    ]))
    expect(result.current.canCreate).toBe(false)
    act(() => result.current.setField('userId', 'user-A'))
    expect(result.current.canCreate).toBe(true)
    act(() => result.current.handleCreate())
    await waitFor(() => expect(result.current.createdKey).toBe(response.key))
    expect(create).toHaveBeenCalledExactlyOnceWith({
      name: 'new', kind: 'shared', user_id: 'user-A', organization_id: 'org-A', expires_in_days: 365,
      permissions: ['openai.inference', 'openai.models.read', 'users.manage'],
    })
    expect(list).toHaveBeenCalledTimes(1)
    expect(client.getQueryData(queryKeys.apiKeys())).toEqual([{ ...key, name: 'new', key_prefix: 'sk_new' }])
    expect(JSON.stringify(client.getQueryData(queryKeys.apiKeys()))).not.toContain(response.key)
    expect(result.current.form.name).toBe('')
    act(() => result.current.toggleCreatedKey())
    expect(result.current.showKey).toBe('created')
    act(() => result.current.handleRefresh())
    expect(result.current.createdKey).toBeNull()
    expect(result.current.showKey).toBeNull()
    await waitFor(() => expect(list).toHaveBeenCalledTimes(2))
    act(() => result.current.handleCreate())
    await waitFor(() => expect(result.current.createdKey).toBe(response.key))
    act(() => result.current.handleMainOpenChange(false))
    expect(result.current.createdKey).toBeNull()
    expect(onOpenChange).toHaveBeenCalledExactlyOnceWith(false)
  })

  it('keeps the form after an error, resets it on close and drops the user of another organization', async () => {
    vi.spyOn(apiKeysApi, 'create').mockRejectedValue(new Error('permission denied'))
    const { wrapper } = setup()
    const { result } = renderHook(() => useApiKeyModalViewModel({ open: false, onOpenChange: vi.fn() }), { wrapper })
    act(() => {
      result.current.setField('name', 'batch')
      result.current.setField('organizationId', 'org-A')
      result.current.setField('userId', 'user-A')
    })
    act(() => result.current.handleCreate())
    await waitFor(() => expect(toast).toHaveBeenCalledWith({ title: 'Failed to create API key',
      description: 'permission denied', variant: 'destructive' }))
    expect(result.current.form).toMatchObject({ name: 'batch', userId: 'user-A' })
    act(() => result.current.setField('organizationId', 'org-B'))
    expect(result.current.form.userId).toBe('')
    act(() => result.current.handleCreateOpenChange(false))
    expect(result.current.form).toMatchObject({ name: '', organizationId: '', days: '90' })
  })

  it('never requests the global key list for a viewer and hides it once it is refused', async () => {
    auth.role = 'viewer'
    const list = vi.spyOn(apiKeysApi, 'list').mockResolvedValue([key])
    const { wrapper } = setup()
    const { result, rerender } = renderHook(() => useApiKeyModalViewModel({ open: true, onOpenChange: vi.fn() }), { wrapper })
    await act(async () => {})
    expect(list).not.toHaveBeenCalled()
    auth.role = 'admin'
    rerender()
    await waitFor(() => expect(result.current.apiKeys).toHaveLength(1))
    list.mockRejectedValue(new Error('Admin access required'))
    act(() => result.current.handleRefresh())
    await waitFor(() => expect(result.current.isError).toBe(true))
    expect(result.current.apiKeys).toBeUndefined()
  })

  it('revokes a key and keeps it in the list as revoked', async () => {
    const list = vi.spyOn(apiKeysApi, 'list').mockResolvedValue([key])
    const revoke = vi.spyOn(apiKeysApi, 'revoke').mockImplementation(async () => {
      list.mockResolvedValue([{ ...key, state: 'revoked' }])
    })
    const { wrapper } = setup()
    const { result } = renderHook(() => useApiKeyModalViewModel({ open: true, onOpenChange: vi.fn() }), { wrapper })
    await waitFor(() => expect(result.current.apiKeys).toHaveLength(1))
    expect(result.current.apiKeys?.[0]).toMatchObject({ userLabel: 'alice', issuerLabel: 'root', organizationLabel: 'East' })
    act(() => result.current.setRevokeKey(result.current.apiKeys![0]))
    act(() => result.current.handleRevoke())
    await waitFor(() => expect(result.current.apiKeys?.[0].stateLabel).toBe('Revoked'))
    expect(revoke).toHaveBeenCalledExactlyOnceWith(key.id)
    expect(result.current.revokeKey).toBeNull()
  })

  it('creates a user, refreshes both recipients and users immediately, and clears the generated password on dismissal', async () => {
    const create = vi.spyOn(usersApi, 'create').mockResolvedValue({ user, generated_password: 'one-time-password' })
    const { client, wrapper } = setup()
    const invalidate = vi.spyOn(client, 'invalidateQueries').mockReturnValue(new Promise<void>(() => {}))
    const { result } = renderHook(() => useUserModalViewModel({ open: false, onOpenChange: vi.fn() }), { wrapper })
    act(() => {
      result.current.handleOpenCreateDialog()
      result.current.setFormUsername('alice')
      result.current.setFormEmail('  alice@example.com  ')
    })
    act(() => result.current.handleCreate())
    await waitFor(() => expect(result.current.generatedPassword).toBe('one-time-password'))
    expect(create).toHaveBeenCalledExactlyOnceWith({ username: 'alice', role: 'viewer', email: 'alice@example.com' })
    expect(invalidate.mock.calls).toEqual([
      [{ queryKey: queryKeys.users() }], [{ queryKey: queryKeys.notificationSettings() }],
    ])
    expect(result.current.isCreating).toBe(false)
    expect(result.current.createOpen).toBe(false)
    expect(result.current.formEmail).toBe('')
    act(() => result.current.handleClosePassword())
    expect(result.current.generatedPassword).toBeNull()
    expect(result.current.copied).toBe(false)
  })

  it('retains user edits and reports the original update error without invalidating cached lists', async () => {
    vi.spyOn(usersApi, 'update').mockRejectedValue(new Error('last admin'))
    const { client, wrapper } = setup()
    const invalidate = vi.spyOn(client, 'invalidateQueries')
    const { result } = renderHook(() => useUserModalViewModel({ open: false, onOpenChange: vi.fn() }), { wrapper })
    act(() => result.current.handleOpenEditDialog(user))
    act(() => result.current.setFormEmail('changed@example.com'))
    act(() => result.current.handleUpdate())
    await waitFor(() => expect(toast).toHaveBeenCalledWith({ title: 'Failed to update user',
      description: 'last admin', variant: 'destructive' }))
    expect(result.current.editUser).toEqual(user)
    expect(result.current.formEmail).toBe('changed@example.com')
    expect(invalidate).not.toHaveBeenCalled()
  })

  it('does not acquire or mutate users for a viewer even when opened directly', async () => {
    auth.role = 'viewer'
    const list = vi.spyOn(usersApi, 'list').mockResolvedValue([user])
    const create = vi.spyOn(usersApi, 'create')
    const { wrapper } = setup()
    const { result } = renderHook(() => useUserModalViewModel({ open: true, onOpenChange: vi.fn() }), { wrapper })
    await act(async () => {})
    expect(list).not.toHaveBeenCalled()
    act(() => { result.current.setFormUsername('new@example.com') })
    act(() => result.current.handleCreate())
    expect(create).not.toHaveBeenCalled()
  })

})
