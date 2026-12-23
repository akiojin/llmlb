import { beforeEach, describe, expect, it, vi } from 'vitest'
import { screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { apiKeysApi, ApiError, type ApiKey } from '@/lib/api'
import { organizationsApi, type Org } from '@/lib/api/organizations'
import { deferred, renderPage, viewerUser } from '@/test/render'
import { OrganizationKeys } from './OrganizationKeys'

const key: ApiKey = {
  id: 'shared', name: 'batch', key_prefix: 'sk_batch', kind: 'shared', state: 'active',
  user: { id: 'alice', name: 'alice', service: false }, permissions: ['openai.inference'],
  created_at: '2026-10-01T00:00:00Z', expires_at: '2026-12-30T00:00:00Z', last_used_at: null,
}
const east: Org = { id: 'a', name: 'East', state: 'active', role: 'admin' }
const west: Org = { id: 'b', name: 'West', state: 'active', role: 'admin' }

function memberships(...orgs: Org[]) {
  vi.mocked(organizationsApi.mine).mockResolvedValue({ memberships: orgs, invitations: [] })
}
const row = (name: string) => within(screen.getByText(name).closest('tr')!)

describe('OrganizationKeys', () => {
  beforeEach(() => {
    vi.spyOn(organizationsApi, 'mine')
    memberships(east, west, { id: 'c', name: 'South', state: 'active', role: 'member' })
  })
  const open = () => renderPage(<OrganizationKeys account="manager" active />, { user: viewerUser })

  it('offers Stop for active shared keys only and names the issuer by role', async () => {
    vi.spyOn(apiKeysApi, 'listOrganization').mockResolvedValue([
      key,
      { ...key, id: '2', name: 'own', kind: 'personal' },
      { ...key, id: '3', name: 'blocked', kind: 'personal', state: 'unavailable' },
      { ...key, id: '4', name: 'stopped', state: 'revoked' },
      { ...key, id: '5', name: 'old', state: 'expired' },
    ])
    open()
    await screen.findByText('batch')
    expect(screen.getAllByRole('button', { name: /^Stop / }).map(b => b.getAttribute('aria-label'))).toEqual(['Stop batch'])
    expect(row('own').getByText('Personal')).toBeInTheDocument()
    expect(row('blocked').getByText('Unavailable')).toBeInTheDocument()
    expect(row('stopped').getByText('Revoked')).toBeInTheDocument()
    expect(row('old').getByText('Expired')).toBeInTheDocument()
    expect(screen.getAllByRole('cell', { name: 'Global administrator' })).toHaveLength(5)
    const choice = within(screen.getByRole('combobox', { name: 'Organization' }))
    expect(choice.getAllByRole('option').map(o => o.textContent)).toEqual(['East', 'West'])
  })

  it('states organization, key and effect before stopping, then shows the new state', async () => {
    const list = vi.spyOn(apiKeysApi, 'listOrganization').mockResolvedValue([key])
    const stop = vi.spyOn(apiKeysApi, 'stop').mockImplementation(async () => {
      list.mockResolvedValue([{ ...key, state: 'revoked' }])
    })
    const user = userEvent.setup()
    open()
    await user.click(await screen.findByRole('button', { name: 'Stop batch' }))
    const dialog = within(await screen.findByRole('alertdialog'))
    expect(dialog.getByText(/Stop "batch" \(sk_batch\) of East\? The next request with this key is refused/)).toBeInTheDocument()
    await user.click(dialog.getByRole('button', { name: 'Stop' }))
    expect(await screen.findByText('Revoked')).toBeInTheDocument()
    expect(stop).toHaveBeenCalledExactlyOnceWith('a', 'shared')
    expect(screen.queryByRole('button', { name: 'Stop batch' })).not.toBeInTheDocument()
  })

  it('removes the old list and the question when the role is lost while confirming', async () => {
    const list = vi.spyOn(apiKeysApi, 'listOrganization').mockResolvedValue([key])
    vi.spyOn(apiKeysApi, 'stop').mockImplementation(async () => {
      memberships()
      list.mockRejectedValue(new ApiError(404, 'Not found'))
      throw new ApiError(404, 'Not found')
    })
    const user = userEvent.setup()
    open()
    await user.click(await screen.findByRole('button', { name: 'Stop batch' }))
    await user.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Stop' }))
    expect(await screen.findByText('You can no longer manage this key.')).toBeInTheDocument()
    expect(await screen.findByText('You do not administer any organization.')).toBeInTheDocument()
    expect(screen.queryByText('batch')).not.toBeInTheDocument()
    expect(screen.queryByText('API key stopped')).not.toBeInTheDocument()
  })

  it('reports a failure without claiming a change when the audit record cannot be written', async () => {
    vi.spyOn(apiKeysApi, 'listOrganization').mockResolvedValue([key])
    vi.spyOn(apiKeysApi, 'stop').mockRejectedValue(new ApiError(500, 'Database error'))
    const user = userEvent.setup()
    open()
    await user.click(await screen.findByRole('button', { name: 'Stop batch' }))
    await user.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Stop' }))
    expect(await screen.findByText('The key was not changed. Try again.')).toBeInTheDocument()
    await waitFor(() => expect(row('batch').getByText('Active')).toBeInTheDocument())
    expect(screen.queryByText('API key stopped')).not.toBeInTheDocument()
  })

  it('never shows the keys of the previous organization after switching', async () => {
    const second = deferred<ApiKey[]>()
    vi.spyOn(apiKeysApi, 'listOrganization').mockImplementation(id =>
      id === 'a' ? Promise.resolve([key]) : second.promise)
    const user = userEvent.setup()
    open()
    await screen.findByText('batch')
    await user.selectOptions(screen.getByRole('combobox', { name: 'Organization' }), 'b')
    expect(screen.queryByText('batch')).not.toBeInTheDocument()
    second.resolve([{ ...key, id: 'w', name: 'west key' }])
    expect(await screen.findByText('west key')).toBeInTheDocument()
    expect(screen.queryByText('batch')).not.toBeInTheDocument()
  })
})
