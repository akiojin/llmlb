import { screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { authApi } from '@/lib/api'
import { renderWithProviders } from '@/test/render'
import ForgotPasswordPage from './ForgotPassword'

it('records the request and sends the user to an administrator', async () => {
  const forgotPassword = vi.spyOn(authApi, 'forgotPassword').mockResolvedValue(undefined)
  const user = userEvent.setup()
  renderWithProviders(<ForgotPasswordPage />)

  await user.type(screen.getByLabelText('Email'), 'alice@example.com')
  await user.click(screen.getByRole('button', { name: 'Request password reset' }))

  expect(await screen.findByText('Reset requested')).toBeInTheDocument()
  expect(screen.getByText(/Ask your administrator to set a new password for you\./)).toBeInTheDocument()
  expect(screen.queryByText(/link/i)).not.toBeInTheDocument()
  expect(forgotPassword).toHaveBeenCalledExactlyOnceWith('alice@example.com')
})
