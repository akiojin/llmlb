import { screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { expect, it, vi } from 'vitest'
import { authApi } from '@/lib/api'
import { renderWithProviders } from '@/test/render'
import ForgotPasswordPage from './ForgotPassword'

it('points to the mail and to an administrator', async () => {
  const forgotPassword = vi.spyOn(authApi, 'forgotPassword').mockResolvedValue(undefined)
  const user = userEvent.setup()
  renderWithProviders(<ForgotPasswordPage />)

  await user.type(screen.getByLabelText('Email'), 'alice@example.com')
  await user.click(screen.getByRole('button', { name: 'Request password reset' }))

  expect(await screen.findByText('Reset requested')).toBeInTheDocument()
  expect(screen.getByText(/Check your email for a reset link\. If nothing arrives, ask your administrator to set a new password for you\./)).toBeInTheDocument()
  expect(forgotPassword).toHaveBeenCalledExactlyOnceWith('alice@example.com')
})
