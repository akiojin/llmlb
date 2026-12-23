import { describe, expect, it, vi } from 'vitest'
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { deferred, renderPage } from '@/test/render'
import { organizationsApi } from '@/lib/api/organizations'
import { usersApi } from '@/lib/api/users'
import { Organizations } from './Organizations'

describe('Organizations', () => {
  it('creates the initial administrator and clears the one-time response when dismissed', async () => {
    const user = userEvent.setup()
    vi.spyOn(organizationsApi, 'mine').mockResolvedValue({ memberships: [], invitations: [] })
    vi.spyOn(organizationsApi, 'list').mockResolvedValue({ organizations: [] })
    vi.spyOn(usersApi, 'list').mockResolvedValue([])
    const pending = deferred<Awaited<ReturnType<typeof organizationsApi.update>>>()
    const create = vi.spyOn(organizationsApi, 'update').mockReturnValue(pending.promise)
    const { rerender } = renderPage(<Organizations admin account="root" />)
    await user.type(await screen.findByLabelText('Organization name'), 'East')
    await user.click(screen.getByLabelText('Create a new administrator account'))
    await user.type(screen.getByLabelText('New administrator email'), 'alice@example.com')
    await user.click(screen.getByRole('button', { name: 'Create organization' }))
    expect(create).toHaveBeenCalledWith('/api/organizations', 'POST', { name: 'East', administrators: [{ username: 'alice@example.com' }] })
    rerender(<Organizations admin account="root" active={false} />)
    expect(screen.queryByText('Initial password · shown once')).not.toBeInTheDocument()
    pending.resolve({
      organization: { id: 'a', name: 'East', state: 'active' }, initial_passwords: [{ generated_password: 'example' }],
    })
    await waitFor(() => expect(organizationsApi.mine).toHaveBeenCalledTimes(2))
    expect(screen.queryByText('Initial password · shown once')).not.toBeInTheDocument()
    rerender(<Organizations admin account="root" active />)
    await user.click(await screen.findByRole('button', { name: 'Dismiss password' }))
    expect(screen.queryByText('Initial password · shown once')).not.toBeInTheDocument()
  })

  it('switches organizations without rendering the previous member list or granting global rights', async () => {
    const user = userEvent.setup()
    vi.spyOn(organizationsApi, 'mine').mockResolvedValue({ memberships: [
      { id: 'a', name: 'East', state: 'active', role: 'admin' },
      { id: 'b', name: 'West', state: 'active', role: 'member' },
    ], invitations: [] })
    const members = vi.spyOn(organizationsApi, 'members').mockResolvedValue({
      members: [{ user_id: '1', username: 'alice', role: 'admin', service: false, disabled: false }], invitations: [],
    })
    renderPage(<Organizations admin={false} account="user" />)
    await screen.findByText('alice')
    expect(screen.queryByText('Rename')).not.toBeInTheDocument()
    await user.selectOptions(screen.getByRole('combobox', { name: /Current organization/ }), 'b')
    await waitFor(() => expect(screen.queryByText('alice')).not.toBeInTheDocument())
    expect(screen.queryByText('Invite')).not.toBeInTheDocument()
    expect(members).toHaveBeenCalledTimes(1)
  })

  it('states what archiving stops and offers only sign-in accounts as administrators', async () => {
    const account = { role: 'viewer' as const, email: null, created_at: '2026-10-01', service: false, disabled: false }
    vi.spyOn(organizationsApi, 'mine').mockResolvedValue({ memberships: [], invitations: [] })
    vi.spyOn(organizationsApi, 'list').mockResolvedValue({ organizations: [{ id: 'a', name: 'East', state: 'active' }] })
    vi.spyOn(organizationsApi, 'members').mockResolvedValue({
      members: [{ user_id: '1', username: 'batch', role: 'member', service: true, disabled: false }],
      invitations: [], losing_last_membership: 1, active_api_keys: 3,
    })
    vi.spyOn(usersApi, 'list').mockResolvedValue([
      { ...account, id: '1', username: 'batch', service: true },
      { ...account, id: '2', username: 'left', disabled: true },
      { ...account, id: '3', username: 'alice' },
    ])
    renderPage(<Organizations admin account="root" />)
    expect(await screen.findByText(/Revokes 3 active API keys/)).toBeInTheDocument()
    expect(screen.getByText('batch (service account)')).toBeInTheDocument()
    const choices = within(screen.getByRole('combobox', { name: 'Administrator account' }))
    await waitFor(() => expect(choices.getAllByRole('option').map(o => o.textContent)).toEqual(['Select account', 'alice']))
  })

  it('allows a user with no memberships to accept a personal invitation', async () => {
    const user = userEvent.setup()
    vi.spyOn(organizationsApi, 'mine').mockResolvedValue({ memberships: [], invitations: [
      { id: 'i', name: 'East', role: 'member', expires_at: 1800000000 },
    ] })
    const update = vi.spyOn(organizationsApi, 'update').mockResolvedValue({})
    renderPage(<Organizations admin={false} account="user" />)
    await user.click(await screen.findByRole('button', { name: 'Accept invitation' }))
    expect(update).toHaveBeenCalledWith('/api/me/invitations/i/accept', 'POST', {})
    expect(screen.queryByText('Create organization')).not.toBeInTheDocument()
  })
})
