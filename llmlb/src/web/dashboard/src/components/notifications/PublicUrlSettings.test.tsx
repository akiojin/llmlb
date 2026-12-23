import { screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { ApiError, publicUrlApi, type PublicUrlResponse } from '@/lib/api'
import { renderWithProviders } from '@/test/render'
import { PublicUrlSettings } from './PublicUrlSettings'

const unset: PublicUrlResponse = {
  public_url: null,
  password_reset: { state: 'unavailable', reason: 'Public URL is not set' },
  last_error: null,
}
const ready: PublicUrlResponse = {
  public_url: 'https://llmlb.example.com',
  password_reset: { state: 'active', reason: null },
  last_error: null,
}

describe('PublicUrlSettings', () => {
  it('explains why reset links are not mailed, then saves the URL', async () => {
    vi.spyOn(publicUrlApi, 'get').mockResolvedValue(unset)
    const update = vi.spyOn(publicUrlApi, 'update').mockResolvedValue(ready)
    const user = userEvent.setup()
    renderWithProviders(<PublicUrlSettings />)

    expect(await screen.findByText('Reset links are not mailed: Public URL is not set')).toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Save public URL' })).toBeDisabled()
    await user.type(screen.getByLabelText('Public URL'), ' https://llmlb.example.com ')
    await user.click(screen.getByRole('button', { name: 'Save public URL' }))

    expect(await screen.findByText('Reset links are mailed to the sign-in address.')).toBeInTheDocument()
    expect(update).toHaveBeenCalledExactlyOnceWith('https://llmlb.example.com')
    expect(screen.getByLabelText('Public URL')).toHaveValue('https://llmlb.example.com')
  })

  it('clears the URL', async () => {
    vi.spyOn(publicUrlApi, 'get').mockResolvedValue(ready)
    const update = vi.spyOn(publicUrlApi, 'update').mockResolvedValue(unset)
    const user = userEvent.setup()
    renderWithProviders(<PublicUrlSettings />)

    await waitFor(() => expect(screen.getByLabelText('Public URL')).toHaveValue('https://llmlb.example.com'))
    await user.clear(screen.getByLabelText('Public URL'))
    await user.click(screen.getByRole('button', { name: 'Save public URL' }))
    await waitFor(() => expect(update).toHaveBeenCalledExactlyOnceWith(null))
  })

  it('keeps the entry and shows the reason when the server rejects it', async () => {
    vi.spyOn(publicUrlApi, 'get').mockResolvedValue(unset)
    vi.spyOn(publicUrlApi, 'update').mockRejectedValue(new ApiError(400, 'Public URL must use https'))
    const user = userEvent.setup()
    renderWithProviders(<PublicUrlSettings />)

    await user.type(await screen.findByLabelText('Public URL'), 'http://llmlb.example.com')
    await user.click(screen.getByRole('button', { name: 'Save public URL' }))
    expect(await screen.findByRole('alert')).toHaveTextContent('Public URL must use https')
    expect(screen.getByLabelText('Public URL')).toHaveValue('http://llmlb.example.com')
  })

  it('shows the last delivery failure', async () => {
    vi.spyOn(publicUrlApi, 'get').mockResolvedValue({ ...ready, last_error: '2026-12-23 10:00 mail delivery failed' })
    renderWithProviders(<PublicUrlSettings />)
    expect(await screen.findByText('Last delivery failure: 2026-12-23 10:00 mail delivery failed')).toBeInTheDocument()
  })
})
