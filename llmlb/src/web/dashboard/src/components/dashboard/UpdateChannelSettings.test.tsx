import { screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { ApiError, systemApi } from '@/lib/api'
import { renderWithProviders } from '@/test/render'
import { UpdateChannelSettings } from './UpdateChannelSettings'

const candidates = /^Release candidates/
const stable = /^Stable/

describe('UpdateChannelSettings', () => {
  it('shows the saved channel and saves another one', async () => {
    vi.spyOn(systemApi, 'getUpdateChannel').mockResolvedValue({ channel: 'stable' })
    const set = vi.spyOn(systemApi, 'setUpdateChannel').mockResolvedValue({
      channel: 'release_candidates', update: { state: 'up_to_date', checked_at: null },
    })
    const user = userEvent.setup()
    renderWithProviders(<UpdateChannelSettings />)

    expect(await screen.findByRole('radio', { name: stable })).toBeChecked()
    // The risk is stated where the choice is made.
    expect(screen.getByRole('radio', { name: candidates })).toHaveAccessibleName(/not been fully tested/)
    const save = screen.getByRole('button', { name: 'Save update channel' })
    expect(save).toBeDisabled()

    await user.click(screen.getByRole('radio', { name: candidates }))
    expect(set).not.toHaveBeenCalled()
    await user.click(save)
    await waitFor(() => expect(set).toHaveBeenCalledExactlyOnceWith('release_candidates'))
    await waitFor(() => expect(save).toBeDisabled())
    expect(screen.getByRole('radio', { name: candidates })).toBeChecked()
  })

  it('keeps the choice and shows why the server refused it', async () => {
    vi.spyOn(systemApi, 'getUpdateChannel').mockResolvedValue({ channel: 'release_candidates' })
    vi.spyOn(systemApi, 'setUpdateChannel')
      .mockRejectedValue(new ApiError(409, 'Cancel the scheduled update to v6.9.0-rc.1 first'))
    const user = userEvent.setup()
    renderWithProviders(<UpdateChannelSettings />)

    await user.click(await screen.findByRole('radio', { name: stable }))
    await user.click(screen.getByRole('button', { name: 'Save update channel' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Cancel the scheduled update to v6.9.0-rc.1 first')
    expect(screen.getByRole('radio', { name: stable })).toBeChecked()
    expect(screen.getByRole('button', { name: 'Save update channel' })).toBeEnabled()
  })

  it('offers a retry when the channel cannot be loaded', async () => {
    const get = vi.spyOn(systemApi, 'getUpdateChannel').mockRejectedValueOnce(new Error('offline'))
    const user = userEvent.setup()
    renderWithProviders(<UpdateChannelSettings />)
    expect(await screen.findByRole('alert')).toHaveTextContent('Failed to load the update channel')
    get.mockResolvedValue({ channel: 'stable' })
    await user.click(screen.getByRole('button', { name: 'Retry' }))
    expect(await screen.findByRole('radio', { name: stable })).toBeChecked()
  })
})
