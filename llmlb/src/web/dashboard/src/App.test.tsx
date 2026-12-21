import { act, screen } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import { adminUser, viewerUser, deferred, renderWithProviders, type TestUser } from '@/test/render'
import App from './App'

// App owns routing only. Each page has its own test file, so the pages are
// replaced by markers that expose the props App passes to them.
vi.mock('@/pages/Dashboard', () => ({
  default: () => <div data-testid="page">dashboard</div>,
}))
vi.mock('@/pages/LoadBalancerPlayground', () => ({
  default: ({ initialModel }: { initialModel?: string }) => (
    <div data-testid="page">lb-playground model={initialModel ?? 'none'}</div>
  ),
}))
vi.mock('@/pages/EndpointPlayground', () => ({
  default: ({ endpointId, onBack }: { endpointId: string; onBack: () => void }) => (
    <div data-testid="page">playground endpoint={endpointId}<button onClick={onBack} aria-label="back" /></div>
  ),
}))

afterEach(() => {
  window.location.hash = ''
})

async function renderAt(hash: string) {
  window.location.hash = hash
  renderWithProviders(<App />)
  return (await screen.findByTestId('page')).textContent
}

describe('App', () => {
  it('shows a loading indicator until the session check completes', async () => {
    const session = deferred<TestUser>()
    renderWithProviders(<App />, { user: session.promise })

    expect(screen.getByText('Loading...')).toBeInTheDocument()
    expect(screen.queryByTestId('page')).not.toBeInTheDocument()

    await act(async () => session.resolve(adminUser))

    expect(screen.queryByText('Loading...')).not.toBeInTheDocument()
    expect(screen.getByTestId('page')).toHaveTextContent('dashboard')
  })

  it.each(['#playground/ep-42', '#audit-log'])('rejects a viewer at %s', async hash => {
    window.location.hash = hash
    renderWithProviders(<App />, { user: viewerUser })
    expect(await screen.findByTestId('page')).toHaveTextContent('dashboard')
  })

  it.each([
    ['', 'dashboard'],
    ['#audit-log', 'dashboard'],
    ['#lb-playground', 'lb-playground model=none'],
    ['#lb-playground?model=gpt-oss%3A20b', 'lb-playground model=gpt-oss:20b'],
    ['#playground/ep-42', 'playground endpoint=ep-42'],
    ['#playground/', 'dashboard'],
    ['#unknown-route', 'dashboard'],
  ])('routes %j to %j', async (hash, expected) => {
    expect(await renderAt(hash)).toBe(expected)
  })

  it('follows hash changes after the first render', async () => {
    await renderAt('')

    await act(async () => {
      window.location.hash = '#playground/ep-42'
      window.dispatchEvent(new HashChangeEvent('hashchange'))
    })

    expect(screen.getByTestId('page')).toHaveTextContent('playground endpoint=ep-42')
  })

  it('returns to the dashboard and clears the hash when a page calls onBack', async () => {
    await renderAt('#playground/ep-42')

    await userEvent.setup().click(screen.getByRole('button', { name: 'back' }))

    expect(screen.getByTestId('page')).toHaveTextContent('dashboard')
    expect(window.location.hash).toBe('')
  })
})
