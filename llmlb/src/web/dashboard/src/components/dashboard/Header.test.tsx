import { screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { beforeEach, describe, expect, it, vi } from 'vitest'
import { notificationsApi, registrationRequestsApi } from '@/lib/api'
import { adminUser, deferred, renderWithProviders, viewerUser } from '@/test/render'
import { Header } from './Header'
import { Navigation } from './Navigation'
import { NotificationSettings } from '../notifications/NotificationSettings'

beforeEach(() => {
  vi.spyOn(registrationRequestsApi, 'list').mockResolvedValue([])
})

describe('Header user menu', () => {
  it('leaves management navigation out of the user menu and opens notifications in Settings', async () => {
    const get = vi.spyOn(notificationsApi, 'get').mockReturnValue(deferred<never>().promise)
    const user = userEvent.setup()
    renderWithProviders(<><Header user={adminUser} /><NotificationSettings /></>)
    await user.click(screen.getByRole('button', { name: 'User menu' }))
    await screen.findByRole('menuitem', { name: 'Sign out' })
    expect(screen.queryByRole('menuitem', { name: /Notifications|Manage Users|Audit Log|API Keys/ })).toBeNull()
    await user.keyboard('{Escape}')
    await user.click(screen.getByRole('button', { name: 'Notifications' }))
    expect(await screen.findByRole('dialog', { name: 'Notifications' })).toBeInTheDocument()
    expect(get).toHaveBeenCalledOnce()
  })

  it('does not offer the notification settings to a viewer', async () => {
    const get = vi.spyOn(notificationsApi, 'get')
    const user = userEvent.setup()
    renderWithProviders(<Header user={viewerUser} />, { user: viewerUser })

    await user.click(screen.getByRole('button', { name: 'User menu' }))

    expect(await screen.findByRole('menuitem', { name: 'Sign out' })).toBeInTheDocument()
    expect(screen.queryByRole('menuitem', { name: 'Notifications' })).not.toBeInTheDocument()
    expect(get).not.toHaveBeenCalled()
  })
})


it('shows an administrator the pending count next to Manage Users', async () => {
  vi.mocked(registrationRequestsApi.list).mockResolvedValue([
    { id: 'request-one', username: 'one@example.com', created_at: '2026-10-01T00:00:00Z' },
  ])
  renderWithProviders(<Navigation admin keys active="overview" version={null} />)
  expect(await screen.findByTestId('pending-registration-count')).toHaveTextContent('1')
  expect(screen.queryByRole('menuitem', { name: 'Invitation Codes' })).not.toBeInTheDocument()
})
