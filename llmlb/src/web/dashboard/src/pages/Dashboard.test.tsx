import { registrationRequestsApi } from '@/lib/api'
import { readFileSync } from 'node:fs'
import { act, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { organizationsApi } from '@/lib/api/organizations'
import {
  apiKeysApi,
  auditLogApi,
  usersApi,
  dashboardApi,
  modelsApi,
  systemApi,
  type DashboardEndpoint,
  type DashboardOverview,
  type RequestResponsesPage,
  type SystemInfo,
} from '@/lib/api'
import * as clipboard from '@/lib/utils'
import { FakeWebSocket } from '@/test/fake-websocket'
import { deferred, renderPage, viewerUser } from '@/test/render'
import Dashboard from './Dashboard'

const endpoint: DashboardEndpoint = {
  id: 'ep-1',
  name: 'gpu-box-1',
  base_url: 'http://192.0.2.20:8080',
  status: 'online',
  endpoint_type: 'xllm',
  health_check_interval_secs: 30,
  inference_timeout_secs: 600,
  error_count: 0,
  registered_at: '2026-09-30T00:00:00Z',
  model_count: 2,
  total_requests: 10,
  successful_requests: 9,
  failed_requests: 1,
}

const overview: DashboardOverview = {
  endpoints: [endpoint],
  operations: {
    health: 'healthy',
    total_endpoints: 1,
    online_endpoints: 1,
    pending_endpoints: 0,
    registering_endpoints: 0,
    offline_endpoints: 0,
    error_endpoints: 0,
    total_requests: 10,
    successful_requests: 9,
    failed_requests: 1,
    success_rate: 0.9,
    active_requests: 0,
    queued_requests: 0,
    average_response_time_ms: 120,
    output_tps: 42.5,
    total_input_tokens: 1000,
    total_output_tokens: 2000,
    total_tokens: 3000,
    last_registered_at: null,
    last_seen_at: null,
  },
  capacity: {
    total_models: 2,
    gpu_capable_endpoints: 1,
    gpu_telemetry_endpoints: 0,
    total_gpu_memory_bytes: null,
    used_gpu_memory_bytes: null,
    gpu_memory_usage_percent: null,
    telemetry_status: 'unavailable',
  },
  action_items: [],
  history: [],
  endpoint_tps: [],
  generated_at: '2026-10-01T00:00:00Z',
  generation_time_ms: 3,
}

const systemInfo: SystemInfo = {
  version: '6.2.0',
  pid: 4242,
  in_flight: 0,
  update: { state: 'up_to_date' },
}

const requestResponses: RequestResponsesPage = {
  records: [
    {
      id: 'req-1',
      timestamp: '2026-10-01T00:00:00Z',
      request_type: 'chat',
      model: 'history-only-model',
      endpoint_id: 'ep-1',
      endpoint_name: 'gpu-box-1',
      duration_ms: 250,
      status: { type: 'success' },
    },
  ],
  total_count: 1,
  page: 1,
  per_page: 100,
}

function stubDashboardApis() {
  return {
    getDailyTokenStats: vi.spyOn(dashboardApi, 'getDailyTokenStats').mockResolvedValue([]),
    getActivity: vi.spyOn(dashboardApi, 'getActivity').mockResolvedValue({
      timestamp: '2026-10-01T00:00:00Z', bucket_seconds: 1, window_seconds: 60,
      total: { active_requests: 0, queued_requests: 0, requests_per_second: Array(60).fill(0) },
      endpoints: [],
    }),
    getOverview: vi.spyOn(dashboardApi, 'getOverview').mockResolvedValue(overview),
    getEndpoints: vi.spyOn(dashboardApi, 'getEndpoints').mockResolvedValue([endpoint]),
    getRequestResponses: vi
      .spyOn(dashboardApi, 'getRequestResponses')
      .mockResolvedValue(requestResponses),
    getSystem: vi.spyOn(systemApi, 'getSystem').mockResolvedValue(systemInfo),
    getVersion: vi.spyOn(systemApi, 'getVersion').mockResolvedValue({ version: '6.2.0' }),
    getRegistered: vi.spyOn(modelsApi, 'getRegistered').mockResolvedValue([]),
  }
}

describe('Dashboard', () => {
  let api: ReturnType<typeof stubDashboardApis>

  beforeEach(() => {
    window.history.replaceState(null, '', '/dashboard/')
    vi.spyOn(registrationRequestsApi, 'list').mockResolvedValue([])
    vi.spyOn(organizationsApi, 'mine').mockResolvedValue({ memberships: [], invitations: [] })
    vi.spyOn(organizationsApi, 'list').mockResolvedValue({ organizations: [{ id: 'a', name: 'East', state: 'active' }] })
    api = stubDashboardApis()
    // Freeze polling without freezing React Query's notifications or DOM waits.
    vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
  })

  afterEach(() => {
    vi.useRealTimers()
  })

  it('keeps data, state and commands in the dashboard ViewModel', () => {
    const source = readFileSync('src/pages/Dashboard.tsx', 'utf8')

    expect(source).toMatch(/\buseDashboardViewModel\s*\(/)
    const hooks = [...source.matchAll(/\b(use[A-Z]\w*)\s*(?:<[^>]*>)?\s*\(/g)]
      .map((match) => match[1])
    expect(hooks).toEqual(['useDashboardViewModel'])
    expect(source).not.toMatch(/\b\w+Api\s*\.\s*\w+\s*\(/)
    expect(source).not.toMatch(/\bSYSTEM_INFO_QUERY_KEY\b|\binvalidateQueries\s*\(/)
  })

  it('switches from the loading state to the operations overview', async () => {
    const response = deferred<DashboardOverview>()
    api.getOverview.mockReturnValue(response.promise)
    renderPage(<Dashboard />)

    const operations = await screen.findByRole('region', { name: 'Operations overview' })
    expect(within(operations).queryByText('Healthy')).not.toBeInTheDocument()

    response.resolve(overview)

    expect(await within(operations).findByText('Healthy')).toBeInTheDocument()
    expect(within(operations).getByText('42.5 tok/s')).toBeInTheDocument()
  })

  it('opens operations first and navigates to the endpoint inventory', async () => {
    renderPage(<Dashboard />)
    await screen.findByText('gpu-box-1')
    const nav = within(screen.getByRole('navigation', { name: 'Dashboard' }))
    expect(nav.getAllByRole('link').map(link => link.textContent)).toEqual([
      'Overview', 'Endpoints', 'Models', 'Organizations', 'Users', 'API Keys', 'Audit log', 'Settings',
    ])
    expect(nav.getByRole('link', { name: 'Overview' })).toHaveAttribute('aria-current', 'page')
    await userEvent.setup().click(nav.getByRole('link', { name: 'Endpoints' }))
    await waitFor(() => expect(nav.getByRole('link', { name: 'Endpoints' })).toHaveAttribute('aria-current', 'page'))
    expect(await screen.findByText('gpu-box-1')).toBeInTheDocument()
  })

  it('compares measured online throughput without treating a missing sample as zero', async () => {
    const endpoints = [
      endpoint,
      { ...endpoint, id: 'ep-2', name: 'No sample' },
      { ...endpoint, id: 'ep-3', name: 'Offline', status: 'offline' as const },
    ]
    api.getEndpoints.mockResolvedValue(endpoints)
    api.getOverview.mockResolvedValue({
      ...overview,
      endpoint_tps: endpoints.map(({ id }, i) => ({
        endpoint_id: id, aggregate_tps: [0, null, 15][i], model_count: 1, total_output_tokens: 0, total_requests: 1,
      })),
    })
    renderPage(<Dashboard />)
    expect(await screen.findByText('0.0 tok/s')).toBeInTheDocument()
    expect(screen.queryByText('15.0 tok/s')).not.toBeInTheDocument()
    expect(screen.getAllByText('No sample')).toHaveLength(1)
  })

  it('does not expose tenant or operational controls to a viewer through a direct URL', async () => {
    window.history.replaceState(null, '', '/dashboard/#users')
    renderPage(<Dashboard />, { user: viewerUser })
    expect(await screen.findByText('Healthy')).toBeInTheDocument()
    expect(screen.queryByRole('link', { name: 'Users' })).not.toBeInTheDocument()
    expect(screen.queryByRole('link', { name: 'Audit log' })).not.toBeInTheDocument()
    expect(screen.getByRole('link', { name: 'Overview' })).toHaveAttribute('aria-current', 'page')
  })

  it.each(['member', 'admin'] as const)('gives a key list to an organization %s only if they administer it', async role => {
    vi.mocked(organizationsApi.mine).mockResolvedValue({
      memberships: [{ id: 'a', name: 'East', state: 'active', role }], invitations: [],
    })
    const global = vi.spyOn(apiKeysApi, 'list')
    const list = vi.spyOn(apiKeysApi, 'listOrganization').mockResolvedValue([])
    window.history.replaceState(null, '', '/dashboard/#keys')
    renderPage(<Dashboard />, { user: viewerUser })
    if (role === 'admin') {
      expect(await screen.findByText('No API keys')).toBeInTheDocument()
      expect(screen.getByRole('link', { name: 'API Keys' })).toHaveAttribute('aria-current', 'page')
    } else {
      expect(await screen.findByText('You do not administer any organization.')).toBeInTheDocument()
      expect(screen.queryByRole('link', { name: 'API Keys' })).not.toBeInTheDocument()
      expect(list).not.toHaveBeenCalled()
    }
    expect(screen.queryByRole('button', { name: 'Create Key' })).not.toBeInTheDocument()
    expect(global).not.toHaveBeenCalled()
  })

  it('shows the request history when the Requests tab is selected', async () => {
    renderPage(<Dashboard />)
    await screen.findByText('gpu-box-1')
    expect(screen.queryByText('history-only-model')).not.toBeInTheDocument()

    await userEvent.setup().click(screen.getByRole('link', { name: 'Requests' }))

    expect(await screen.findByText('history-only-model')).toBeInTheDocument()
    expect(api.getRequestResponses).toHaveBeenCalledWith({ limit: 100 })
  })

  it('keeps navigation and the audit log usable if overview fails', async () => {
    api.getOverview.mockRejectedValue(new Error('overview unavailable'))
    const list = vi.spyOn(auditLogApi, 'list').mockResolvedValue({ items: [], total: 0, page: 1, per_page: 20 })
    renderPage(<Dashboard />)
    await screen.findByText('overview unavailable')
    await userEvent.setup().click(screen.getByRole('link', { name: 'Audit log' }))
    await waitFor(() => expect(list).toHaveBeenCalled())
    expect(screen.getByRole('main', { name: 'Audit log' })).toBeInTheDocument()
    expect(screen.queryByText('overview unavailable')).not.toBeInTheDocument()
    expect(screen.getByRole('button', { name: 'Retry overview' })).toBeInTheDocument()
  })

  it.each(['Escape', 'Cancel'])('returns focus to Create Key after %s', async action => {
    vi.spyOn(apiKeysApi, 'list').mockResolvedValue([])
    const user = userEvent.setup()
    renderPage(<Dashboard />)
    await user.click(await screen.findByRole('link', { name: 'API Keys' }))
    const trigger = await screen.findByRole('button', { name: 'Create Key' })
    await user.click(trigger)
    const dialog = await screen.findByRole('dialog', { name: 'Create API Key' })
    if (action === 'Escape') await user.keyboard('{Escape}')
    else await user.click(within(dialog).getByRole('button', { name: 'Cancel' }))
    await waitFor(() => expect(trigger).toHaveFocus())
  })

  it.each(['Users', 'API Keys'])('delivers a late %s creation result only on return', async section => {
    const users = section === 'Users'
    const pending = deferred<void>()
    vi.spyOn(usersApi, 'list').mockResolvedValue([])
    vi.spyOn(apiKeysApi, 'list').mockResolvedValue([])
    vi.spyOn(organizationsApi, 'members').mockResolvedValue({
      members: [{ user_id: '1', username: 'alice', role: 'member', service: false, disabled: false }], invitations: [],
    })
    const createUser = vi.spyOn(usersApi, 'create').mockImplementation(async () => {
      await pending.promise
      return {
        user: { id: 'new', username: 'new@example.com', role: 'viewer', created_at: '2026-10-01', email: null, service: false, disabled: false },
        generated_password: 'test-only',
      }
    })
    const createKey = vi.spyOn(apiKeysApi, 'create').mockImplementation(async () => {
      await pending.promise
      return {
        id: 'new', name: 'demo', key: 'test-only', key_prefix: 'demo', created_at: '2026-10-01', permissions: [],
        kind: 'personal', user: null, expires_at: '2026-12-30', last_used_at: null, state: 'active',
      }
    })
    const user = userEvent.setup()
    renderPage(<Dashboard />)
    const navigate = async (name: string) => {
      await user.click(await screen.findByRole('link', { name }))
      await screen.findByRole('main', { name })
    }
    await navigate(section)
    await user.click(await screen.findByRole('button', { name: users ? 'Add User' : 'Create Key' }))
    const dialog = within(await screen.findByRole('dialog'))
    await user.type(dialog.getByLabelText(users ? 'Email' : 'Name'), users ? 'new@example.com' : 'demo')
    if (!users) {
      await user.selectOptions(dialog.getByLabelText('Organization'), await dialog.findByRole('option', { name: 'East' }))
      await user.selectOptions(dialog.getByLabelText('User'), await dialog.findByRole('option', { name: 'alice' }))
    }
    await user.click(dialog.getByRole('button', { name: 'Create' }))
    await waitFor(() => expect(users ? createUser : createKey).toHaveBeenCalledOnce())
    await user.click(dialog.getByRole('button', { name: 'Cancel' }))
    await navigate('Overview')
    await act(async () => { pending.resolve() })
    const result = users ? 'User Created Successfully' : 'API Key Created Successfully'
    expect(screen.queryByText(result)).not.toBeInTheDocument()
    await user.click(screen.getByRole('link', { name: section }))
    expect(await screen.findByText(result)).toBeInTheDocument()
    const copy = deferred<clipboard.ClipboardCopyResult>()
    const write = vi.spyOn(clipboard, 'copyToClipboard').mockReturnValue(copy.promise)
    const manual = vi.spyOn(clipboard, 'selectTextForManualCopy')
    await user.click(screen.getByRole('button', { name: users ? 'Copy initial password' : 'Copy full API key' }))
    const signal = write.mock.calls[0][1]
    // History navigation can leave the section even while the password dialog is open.
    await act(async () => {
      window.location.hash = 'overview'
      window.dispatchEvent(new HashChangeEvent('hashchange'))
    })
    await screen.findByRole('main', { name: 'Overview' })
    expect(signal?.aborted).toBe(true)
    await act(async () => { copy.resolve({ method: 'manual' }) })
    expect(manual).not.toHaveBeenCalled()
    expect(screen.queryByText(result)).not.toBeInTheDocument()
    if (users) {
      await user.click(screen.getByRole('link', { name: section }))
      await user.click(await screen.findByRole('button', { name: 'I have saved the password' }))
      await navigate('Overview')
    }
    await navigate(section)
    expect(screen.queryByText(result)).not.toBeInTheDocument()
  })

  it('denies the legacy audit link to viewers before requesting logs', async () => {
    window.history.replaceState(null, '', '/dashboard/#audit-log')
    const list = vi.spyOn(auditLogApi, 'list')
    renderPage(<Dashboard />, { user: viewerUser })
    await screen.findByRole('main', { name: 'Overview' })
    expect(window.location.hash).toBe('#overview')
    expect(list).not.toHaveBeenCalled()
    expect(screen.getByText('Success · All time')).toBeInTheDocument()
  })

  it('redirects the legacy audit link to the admin dashboard section', async () => {
    window.history.replaceState(null, '', '/dashboard/#audit-log')
    vi.spyOn(auditLogApi, 'list').mockResolvedValue({ items: [], total: 0, page: 1, per_page: 20 })
    renderPage(<Dashboard />)
    expect(await screen.findByRole('main', { name: 'Audit log' })).toBeInTheDocument()
    expect(window.location.hash).toBe('#audit')
  })

  it('marks local model availability unknown when endpoints fail', async () => {
    window.history.replaceState(null, '', '/dashboard/#models')
    vi.spyOn(dashboardApi, 'getAllModelStats').mockResolvedValue([])
    api.getEndpoints.mockRejectedValue(new Error('offline'))
    api.getRegistered.mockResolvedValue([{
      name: 'local-model', ready: true, lifecycle_status: 'registered',
      tags: [], endpoint_ids: ['ep-1'], supported_apis: [],
    }])
    renderPage(<Dashboard />)
    const row = await screen.findByRole('row', { name: /local-model/ })
    expect(row).not.toHaveTextContent(/available/i)
    expect(row).toHaveTextContent('—')
  })

  it('shows the error state and reloads on Try again', async () => {
    api.getOverview.mockRejectedValueOnce(new Error('overview unavailable'))
    renderPage(<Dashboard />)

    expect(await screen.findByRole('heading', { name: 'Failed to load dashboard' })).toBeInTheDocument()
    expect(screen.getByText('overview unavailable')).toBeInTheDocument()
    expect(screen.queryByRole('tab')).not.toBeInTheDocument()

    await userEvent.setup().click(screen.getByRole('button', { name: 'Try again' }))

    // The polling clock is frozen: retry must issue the request immediately.
    expect(api.getOverview).toHaveBeenCalledTimes(2)
    expect(await screen.findByText('gpu-box-1')).toBeInTheDocument()
  })

  it('polls the overview every five seconds while the live connection is closed', async () => {
    renderPage(<Dashboard />)
    await screen.findByText('gpu-box-1')
    expect(api.getOverview).toHaveBeenCalledTimes(1)

    await act(() => vi.advanceTimersByTimeAsync(4999))
    expect(api.getOverview).toHaveBeenCalledTimes(1)

    await act(() => vi.advanceTimersByTimeAsync(1))
    expect(api.getOverview).toHaveBeenCalledTimes(2)
  })

  it('polls the overview every ten seconds while the live connection is open', async () => {
    renderPage(<Dashboard />)
    await screen.findByText('gpu-box-1')
    act(() => FakeWebSocket.latest().onopen?.())
    expect(api.getOverview).toHaveBeenCalledTimes(1)

    await act(() => vi.advanceTimersByTimeAsync(9999))
    expect(api.getOverview).toHaveBeenCalledTimes(1)

    await act(() => vi.advanceTimersByTimeAsync(1))
    expect(api.getOverview).toHaveBeenCalledTimes(2)
  })

  it('returns to five-second overview polling when the live connection closes', async () => {
    renderPage(<Dashboard />)
    await screen.findByText('gpu-box-1')
    act(() => FakeWebSocket.latest().onopen?.())
    act(() => FakeWebSocket.latest().onclose?.())
    expect(api.getOverview).toHaveBeenCalledTimes(1)

    await act(() => vi.advanceTimersByTimeAsync(4999))
    expect(api.getOverview).toHaveBeenCalledTimes(1)

    await act(() => vi.advanceTimersByTimeAsync(1))
    expect(api.getOverview).toHaveBeenCalledTimes(2)
  })

  it('subscribes admins to live dashboard events', async () => {
    renderPage(<Dashboard />)
    await screen.findByText('gpu-box-1')

    await waitFor(() =>
      expect(FakeWebSocket.latest().url).toBe(`ws://${window.location.host}/ws/dashboard`),
    )
  })

  it('keeps the WebSocket pill live when only the activity fetch is delayed', async () => {
    renderPage(<Dashboard />)
    await screen.findByText('gpu-box-1')
    act(() => FakeWebSocket.latest().onopen?.())
    expect(screen.getByTestId('activity-connection-status')).toHaveTextContent('Live · WebSocket')
    api.getActivity.mockRejectedValue(new Error('activity unavailable'))
    act(() => FakeWebSocket.latest().receive(JSON.stringify({ changed: 'metrics' })))
    await waitFor(() => expect(screen.getByTestId('activity-connection-status')).toHaveTextContent('Update delayed'))
    expect(screen.getByTestId('activity-connection-status')).toHaveTextContent('Live · WebSocket')
    expect(screen.getByTestId('activity-connection-status')).not.toHaveTextContent('WebSocket offline')
    expect(screen.getByRole('region', { name: 'Request activity' })).toHaveTextContent('Last known activity')
    const requests = api.getActivity.mock.calls.length
    await userEvent.setup().click(screen.getByRole('button', { name: 'Retry activity' }))
    expect(api.getActivity).toHaveBeenCalledTimes(requests + 1)
  })

  // Keep the real ViewModels and query hooks: these counts tie their declared
  // subscriptions to the queries the page runs. With polling frozen, only the
  // event can trigger these refetches.
  it('reloads the overview and the request history when an endpoint event arrives', async () => {
    renderPage(<Dashboard />)
    await screen.findByText('gpu-box-1')
    await waitFor(() => expect(api.getRequestResponses).toHaveBeenCalledTimes(1))
    expect(api.getOverview).toHaveBeenCalledTimes(1)

    act(() => {
      FakeWebSocket.latest().receive(
        JSON.stringify({ changed: 'endpoints', id: 'ep-2' }),
      )
    })

    expect(api.getOverview).toHaveBeenCalledTimes(2)
    expect(api.getRequestResponses).toHaveBeenCalledTimes(2)
    expect(api.getSystem).toHaveBeenCalledTimes(1)
  })

  it('reloads the system info when the update state changes', async () => {
    renderPage(<Dashboard />)
    await screen.findByText('gpu-box-1')
    await waitFor(() => expect(api.getSystem).toHaveBeenCalledTimes(1))

    act(() => {
      FakeWebSocket.latest().receive(JSON.stringify({ changed: 'system' }))
    })

    expect(api.getSystem).toHaveBeenCalledTimes(2)
    expect(api.getOverview).toHaveBeenCalledTimes(1)
  })

  it('limits viewers to the model list', async () => {
    renderPage(<Dashboard />, { user: viewerUser })

    expect(await screen.findByText('Healthy')).toBeInTheDocument()
    expect(screen.queryByRole('tab')).not.toBeInTheDocument()
    expect(api.getRegistered).toHaveBeenCalledWith('canonical')
    expect(api.getEndpoints).not.toHaveBeenCalled()
    expect(api.getRequestResponses).not.toHaveBeenCalled()
    expect(api.getSystem).not.toHaveBeenCalled()
    expect(api.getActivity).toHaveBeenCalled()
    expect(FakeWebSocket.instances).toHaveLength(0)
  })
})
