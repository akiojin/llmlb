import { organizationsApi } from '@/lib/api/organizations'
import { usersApi } from '@/lib/api/users'
import { registrationRequestsApi } from '@/lib/api'
import { act, screen, waitFor, within } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { afterEach, describe, expect, it, vi } from 'vitest'
import {
  dashboardApi,
  modelsApi,
  systemApi,
  type DashboardOverview,
  type SystemInfo,
  type UpdateState,
} from '@/lib/api'
import { FakeWebSocket } from '@/test/fake-websocket'
import type { HistoryEntry } from '@/lib/api/system'
import { deferred, renderPage, viewerUser, type TestUser } from '@/test/render'
import Dashboard from './Dashboard'

const overview: DashboardOverview = {
  endpoints: [],
  operations: {
    health: 'empty',
    total_endpoints: 0,
    online_endpoints: 0,
    pending_endpoints: 0,
    registering_endpoints: 0,
    offline_endpoints: 0,
    error_endpoints: 0,
    total_requests: 0,
    successful_requests: 0,
    failed_requests: 0,
    success_rate: null,
    active_requests: 0,
    queued_requests: 0,
    average_response_time_ms: null,
    output_tps: null,
    total_input_tokens: 0,
    total_output_tokens: 0,
    total_tokens: 0,
    last_registered_at: null,
    last_seen_at: null,
  },
  capacity: {
    total_models: 0,
    gpu_capable_endpoints: 0,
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
  generation_time_ms: 1,
}

const NOW = new Date('2026-10-01T00:00:00Z')

const upToDate: UpdateState = { state: 'up_to_date', checked_at: null }

function available(payload: Extract<UpdateState, { state: 'available' }>['payload']): UpdateState {
  return {
    state: 'available',
    current: '6.2.0',
    latest: '6.3.0',
    release_url: 'https://example.test/releases/v6.3.0',
    payload,
    checked_at: '2026-10-01T00:00:00Z',
  }
}

function candidate(latest: string): UpdateState {
  return { ...available({ payload: 'ready', kind: 'portable' }), latest } as UpdateState
}

const draining: UpdateState = {
  state: 'draining',
  latest: '6.3.0',
  in_flight: 3,
  requested_at: '2026-10-01T00:00:00Z',
  timeout_at: '2026-10-01T00:01:30Z',
}

const applying: UpdateState = {
  state: 'applying',
  latest: '6.3.0',
  method: 'installer',
  phase: 'running_installer',
  phase_message: 'Running the installer',
  timeout_at: '2026-10-01T00:02:05Z',
}

function failed(latest: string | null): UpdateState {
  return {
    state: 'failed',
    latest,
    release_url: latest ? 'https://example.test/releases/v6.3.0' : null,
    message: 'checksum mismatch',
    failed_at: '2026-10-01T00:00:00Z',
  }
}

interface Scenario {
  /** `'unavailable'` makes `/api/system` fail, so no update state is known. */
  update?: UpdateState | 'unavailable'
  system?: Partial<SystemInfo>
  history?: HistoryEntry[]
  user?: TestUser
}

function systemInfo(update: UpdateState, system: Partial<SystemInfo> = {}): SystemInfo {
  return { version: '6.2.0', pid: 1, in_flight: 0, update, ...system }
}

async function renderDashboard({ update = upToDate, system, history = [], user }: Scenario = {}) {
  vi.spyOn(dashboardApi, 'getActivity').mockResolvedValue({
    timestamp: '2026-10-01T00:00:00Z', bucket_seconds: 1, window_seconds: 60,
    total: { active_requests: 0, queued_requests: 0, requests_per_second: Array(60).fill(0) },
    endpoints: [],
  })
  vi.spyOn(dashboardApi, 'getDailyTokenStats').mockResolvedValue([])
  vi.spyOn(dashboardApi, 'getOverview').mockResolvedValue(overview)
  vi.spyOn(dashboardApi, 'getEndpoints').mockResolvedValue([])
  vi.spyOn(dashboardApi, 'getRequestResponses').mockResolvedValue({
    records: [],
    total_count: 0,
    page: 1,
    per_page: 100,
  })
  vi.spyOn(systemApi, 'getVersion').mockResolvedValue({ version: '6.2.0' })
  vi.spyOn(modelsApi, 'getRegistered').mockResolvedValue([])
  const getSystem = vi.spyOn(systemApi, 'getSystem')
  const getUpdateHistory = vi.spyOn(systemApi, 'getUpdateHistory').mockResolvedValue({ history })
  if (update === 'unavailable') {
    getSystem.mockRejectedValue(new Error('system unavailable'))
  } else {
    getSystem.mockResolvedValue(systemInfo(update, system))
  }

  vi.spyOn(registrationRequestsApi, 'list').mockResolvedValue([])
  renderPage(<Dashboard />, { user })
  await screen.findByText('No endpoints')
  return { getSystem, getUpdateHistory, user: userEvent.setup() }
}

const button = (name: string) => screen.getByRole('button', { name })
const queryButton = (name: string) => screen.queryByRole('button', { name })

// The countdowns are derived from the wall clock; only Date is faked so that
// React Query and Testing Library keep their real timers.
function freezeClock() {
  vi.useFakeTimers({ toFake: ['Date'], now: NOW })
}

afterEach(() => {
  vi.useRealTimers()
})

describe('Dashboard update banner', () => {
  it.each(['Settings', 'Force update now', 'Rollback to previous version'])(
    'clears %s on page exit',
    async name => {
      vi.spyOn(organizationsApi, 'mine').mockResolvedValue({ memberships: [], invitations: [] })
      vi.spyOn(organizationsApi, 'list').mockResolvedValue({ organizations: [] })
      vi.spyOn(usersApi, 'list').mockResolvedValue([])
      const { user } = await renderDashboard({
        update: name === 'Rollback to previous version' ? upToDate : available({ payload: 'ready', kind: 'portable' }),
        system: { rollback_available: true },
      })
      await user.click(await screen.findByRole('button', { name }))
      const role = name === 'Settings' ? 'dialog' : 'alertdialog'
      await screen.findByRole(role)
      for (const page of ['orgs', 'overview']) {
        act(() => {
          window.location.hash = page
          window.dispatchEvent(new HashChangeEvent('hashchange'))
        })
        await screen.findByRole('main', { name: page === 'orgs' ? 'Organizations' : 'Overview', hidden: true })
      }
      expect(screen.queryByRole(role)).not.toBeInTheDocument()
    },
  )

  describe('status', () => {
    it('stays visible with the check button while the update status is unavailable', async () => {
      await renderDashboard({ update: 'unavailable' })

      expect(screen.getByText('Update status unavailable')).toBeInTheDocument()
      expect(button('Check for updates')).toBeEnabled()
      expect(queryButton('Restart to update')).not.toBeInTheDocument()
      expect(queryButton('Force update now')).not.toBeInTheDocument()
    })

    it('reports an up-to-date installation without update actions', async () => {
      await renderDashboard({ update: upToDate })

      expect(await screen.findByText('Up to date')).toBeInTheDocument()
      expect(screen.getByText('Last checked: unknown')).toBeInTheDocument()
      expect(queryButton('Restart to update')).not.toBeInTheDocument()
      expect(queryButton('Force update now')).not.toBeInTheDocument()
      expect(queryButton('Rollback to previous version')).not.toBeInTheDocument()
    })

    it('offers a restart for an available update whose payload is still preparing', async () => {
      await renderDashboard({ update: available({ payload: 'not_ready' }) })

      expect(await screen.findByText('Update available: v6.3.0')).toBeInTheDocument()
      expect(screen.getByText('Current: v6.2.0')).toBeInTheDocument()
      expect(screen.getByText('Preparing...')).toBeInTheDocument()
      expect(screen.getByRole('link', { name: 'Release' })).toHaveAttribute(
        'href',
        'https://example.test/releases/v6.3.0',
      )
      expect(button('Restart to update')).toBeEnabled()
      expect(button('Force update now')).toBeDisabled()
      expect(button('Force update now')).toHaveAttribute('title', 'Update payload is still preparing')
      // Header badge
      expect(screen.getByText('v6.3.0 available')).toBeInTheDocument()
    })

    it('shows the download progress in bytes and percent', async () => {
      await renderDashboard({
        update: available({
          payload: 'downloading',
          started_at: '2026-10-01T00:00:00Z',
          downloaded_bytes: 5 * 1024 * 1024,
          total_bytes: 10 * 1024 * 1024,
        }),
      })

      expect(await screen.findByText('Downloading: 5MB / 10MB (50%)')).toBeInTheDocument()
      expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '50')
    })

    it('shows an indeterminate download when the size is unknown', async () => {
      await renderDashboard({
        update: available({ payload: 'downloading', started_at: '2026-10-01T00:00:00Z' }),
      })

      expect(await screen.findByText('Downloading...')).toBeInTheDocument()
      expect(screen.queryByRole('progressbar')).not.toBeInTheDocument()
    })

    it('enables the force update once the payload is ready', async () => {
      await renderDashboard({ update: available({ payload: 'ready', kind: 'portable' }) })

      expect(await screen.findByText('Ready')).toBeInTheDocument()
      expect(button('Force update now')).toBeEnabled()
    })

    it('reports a failed payload download', async () => {
      await renderDashboard({ update: available({ payload: 'error', message: 'disk full' }) })

      expect(await screen.findByText('Download failed')).toBeInTheDocument()
      expect(button('Force update now')).toBeDisabled()
    })

    it('names a release candidate wherever its version is shown', async () => {
      const { user } = await renderDashboard({ update: candidate('6.3.0-rc.2') })
      expect(await screen.findByText('Update available: v6.3.0-rc.2')).toBeInTheDocument()
      expect(screen.getByText('Release candidate')).toBeInTheDocument()

      await user.click(button('Force update now'))
      expect(await screen.findByRole('alertdialog')).toHaveTextContent('Release candidate')
    })

    it('does not mark a stable release as a candidate', async () => {
      const { user } = await renderDashboard({ update: available({ payload: 'ready', kind: 'portable' }) })
      await screen.findByText('Update available: v6.3.0')
      expect(screen.queryByText('Release candidate')).not.toBeInTheDocument()
      await user.click(button('Force update now'))
      expect(await screen.findByRole('alertdialog')).not.toHaveTextContent('Release candidate')
    })

    it('blocks update actions and counts down while draining', async () => {
      freezeClock()
      await renderDashboard({ update: draining })

      expect(await screen.findByText('Updating to v6.3.0')).toBeInTheDocument()
      expect(screen.getByText('Waiting for in-flight requests: 3')).toBeInTheDocument()
      expect(screen.getByText('Drain timeout in 1:30')).toBeInTheDocument()
      expect(button('Waiting to update... (3)')).toBeDisabled()
      expect(button('Check for updates')).toBeDisabled()
      expect(button('Check for updates')).toHaveAttribute('title', 'Update is in progress')
      expect(queryButton('Force update now')).not.toBeInTheDocument()
      // Header badge
      expect(screen.getByText('Updating...')).toBeInTheDocument()
    })

    it('shows the phase message and the timeout while applying', async () => {
      freezeClock()
      await renderDashboard({ update: applying })

      expect(await screen.findByText('Applying update: v6.3.0')).toBeInTheDocument()
      expect(screen.getByText('Running the installer')).toBeInTheDocument()
      expect(screen.getByText('Apply timeout in 2:05')).toBeInTheDocument()
      expect(button('Applying update...')).toBeDisabled()
      expect(button('Check for updates')).toBeDisabled()
    })

    it.each([
      { name: 'without backend timestamps', timing: {}, waitMs: 300_000 },
      { name: 'with an earlier backend timeout', timing: { timeout_at: '2026-10-01T00:00:10Z' }, waitMs: 10_000 },
      { name: 'from the backend start time', timing: { started_at: '2026-09-30T23:56:00Z' }, waitMs: 60_000 },
      { name: 'with a backend timeout beyond five minutes', timing: { timeout_at: '2026-10-01T00:30:00Z' }, waitMs: 300_000 },
    ])('stops the applying spinner $name even when the server is unavailable', async ({ timing, waitMs }) => {
      vi.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval'], now: NOW })
      const { getSystem } = await renderDashboard({
        update: { state: 'applying', latest: '6.3.0', method: 'installer', ...timing },
      })
      const banner = (await screen.findByText('Applying update: v6.3.0')).closest('section')!
      getSystem.mockRejectedValue(new Error('server restarting'))
      expect(banner.querySelector('.animate-spin')).not.toBeNull()

      await act(async () => { await vi.advanceTimersByTimeAsync(waitMs) })

      expect(await screen.findByText('Update needs attention')).toBeInTheDocument()
      expect(screen.getByText(/Check the server.*manually run the installer/)).toBeInTheDocument()
      expect(banner.querySelector('.animate-spin')).toBeNull()
      expect(queryButton('Applying update...')).not.toBeInTheDocument()
      expect(button('Check for updates')).toBeEnabled()

      getSystem.mockResolvedValue(systemInfo(upToDate, { version: '6.3.0' }))
      act(() => { FakeWebSocket.latest().receive(JSON.stringify({ changed: 'system' })) })
      expect(await screen.findByText('Up to date')).toBeInTheDocument()
      expect(screen.queryByText('Update needs attention')).not.toBeInTheDocument()
      expect(screen.queryByText(/Check the server.*manually run the installer/)).not.toBeInTheDocument()
    })

    it('does not restart the five-minute deadline when applying is polled again', async () => {
      vi.useFakeTimers({ toFake: ['Date', 'setInterval', 'clearInterval'], now: NOW })
      const update: UpdateState = { state: 'applying', latest: '6.3.0', method: 'installer' }
      const { getSystem } = await renderDashboard({ update })
      await screen.findByText('Applying update: v6.3.0')
      await act(async () => { await vi.advanceTimersByTimeAsync(240_000) })
      getSystem.mockResolvedValue(systemInfo({ ...update, phase_message: 'Restarting llmlb' }))
      act(() => { FakeWebSocket.latest().receive(JSON.stringify({ changed: 'system' })) })
      expect(await screen.findByText('Restarting llmlb')).toBeInTheDocument()

      await act(async () => { await vi.advanceTimersByTimeAsync(60_000) })

      expect(await screen.findByText('Update needs attention')).toBeInTheDocument()
    })

    it('lets a failed update with a known target be retried', async () => {
      await renderDashboard({ update: failed('6.3.0') })

      expect(await screen.findByText('checksum mismatch')).toBeInTheDocument()
      // Banner title and header badge
      expect(screen.getAllByText('Update failed')).toHaveLength(2)
      expect(button('Restart to update')).toBeEnabled()
      expect(screen.getByRole('link', { name: 'Release' })).toBeInTheDocument()
      expect(queryButton('Force update now')).not.toBeInTheDocument()
    })

    it('offers no restart for a failed update without a target version', async () => {
      await renderDashboard({ update: failed(null) })

      expect(await screen.findByText('checksum mismatch')).toBeInTheDocument()
      expect(queryButton('Restart to update')).not.toBeInTheDocument()
      expect(screen.queryByRole('link', { name: 'Release' })).not.toBeInTheDocument()
    })

    it('hides the banner and skips the system query for viewers', async () => {
      vi.spyOn(organizationsApi, 'mine').mockResolvedValue({ memberships: [], invitations: [] })
      const { getSystem, getUpdateHistory } = await renderDashboard({
        update: available({ payload: 'not_ready' }),
        user: viewerUser,
      })

      expect(queryButton('Check for updates')).not.toBeInTheDocument()
      expect(screen.queryByText('Update available: v6.3.0')).not.toBeInTheDocument()
      expect(getSystem).not.toHaveBeenCalled()
      expect(getUpdateHistory).not.toHaveBeenCalled()
    })
  })

  describe('operations', () => {
    it('checks for updates, shows the result and throttles the next check', async () => {
      const found = available({ payload: 'not_ready' })
      const checkUpdate = vi.spyOn(systemApi, 'checkUpdate').mockResolvedValue({ update: found })
      const { getSystem, user } = await renderDashboard({ update: upToDate })
      await screen.findByText('Up to date')
      getSystem.mockResolvedValue(systemInfo(found))

      await user.click(button('Check for updates'))

      expect(checkUpdate).toHaveBeenCalledOnce()
      expect(await screen.findByText('Checked for updates')).toBeInTheDocument()
      expect(await screen.findByText('Update available: v6.3.0')).toBeInTheDocument()
      expect(button('Check for updates')).toBeDisabled()
      expect(button('Check for updates')).toHaveAttribute(
        'title',
        'Please wait before checking again',
      )
    })

    it('preserves newer download progress when a delayed update check completes', async () => {
      // Only a system notification may refresh this test's cache; polling
      // must not repair an update state overwritten by the late check response.
      vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
      const response = deferred<{ update: UpdateState }>()
      const checkUpdate = vi.spyOn(systemApi, 'checkUpdate').mockReturnValue(response.promise)
      const { getSystem, user } = await renderDashboard({ update: upToDate })
      await screen.findByText('Up to date')
      getSystem.mockResolvedValue(systemInfo(available({
        payload: 'downloading',
        started_at: '2026-10-01T00:00:00Z',
        downloaded_bytes: 5 * 1024 * 1024,
        total_bytes: 10 * 1024 * 1024,
      })))

      await user.click(button('Check for updates'))
      expect(checkUpdate).toHaveBeenCalledOnce()

      act(() => {
        FakeWebSocket.latest().receive(JSON.stringify({ changed: 'system' }))
      })
      const progress = 'Downloading: 5MB / 10MB (50%)'
      expect(await screen.findByText(progress)).toBeInTheDocument()
      expect(getSystem).toHaveBeenCalledTimes(2)

      await act(async () => {
        response.resolve({ update: available({ payload: 'not_ready' }) })
      })
      expect(await screen.findByText('Checked for updates')).toBeInTheDocument()

      expect(screen.getByText(progress)).toBeInTheDocument()
      expect(screen.queryByText('Preparing...')).not.toBeInTheDocument()
      expect(getSystem).toHaveBeenCalledTimes(2)
    })

    it('preserves the fresh system response when an update check starts without cached system info', async () => {
      vi.useFakeTimers({ toFake: ['setInterval', 'clearInterval'] })
      const checkUpdate = vi.spyOn(systemApi, 'checkUpdate').mockResolvedValue({
        update: available({ payload: 'not_ready' }),
      })
      const { getSystem, user } = await renderDashboard({ update: 'unavailable' })
      expect(await screen.findByText('Update status unavailable')).toBeInTheDocument()
      expect(getSystem).toHaveBeenCalledTimes(1)
      getSystem.mockResolvedValue(systemInfo(available({
        payload: 'downloading',
        started_at: '2026-10-01T00:00:00Z',
        downloaded_bytes: 5 * 1024 * 1024,
        total_bytes: 10 * 1024 * 1024,
      })))

      await user.click(button('Check for updates'))

      expect(checkUpdate).toHaveBeenCalledOnce()
      expect(await screen.findByText('Checked for updates')).toBeInTheDocument()
      expect(await screen.findByText('Downloading: 5MB / 10MB (50%)')).toBeInTheDocument()
      expect(screen.queryByText('Preparing...')).not.toBeInTheDocument()
      expect(getSystem).toHaveBeenCalledTimes(2)
    })

    it('reports a failed update check', async () => {
      vi.spyOn(systemApi, 'checkUpdate').mockRejectedValue(new Error('rate limited'))
      const { user } = await renderDashboard({ update: upToDate })
      await screen.findByText('Up to date')

      await user.click(button('Check for updates'))

      expect(await screen.findByText('Update check failed')).toBeInTheDocument()
      expect(screen.getByText('rate limited')).toBeInTheDocument()
    })

    it.each([
      { queued: true, toast: 'Update queued' },
      { queued: false, toast: 'Applying update' },
    ])('applies the update (queued=$queued)', async ({ queued, toast }) => {
      const applyUpdate = vi
        .spyOn(systemApi, 'applyUpdate')
        .mockResolvedValue({ queued, mode: 'normal' })
      const { user } = await renderDashboard({ update: available({ payload: 'not_ready' }) })

      await user.click(await screen.findByRole('button', { name: 'Restart to update' }))

      expect(applyUpdate).toHaveBeenCalledExactlyOnceWith('6.3.0')
      expect(await screen.findByText(toast)).toBeInTheDocument()
    })

    it.each(['Cancel', 'Escape'])('returns focus to Restart after %s', async (close) => {
      const { user } = await renderDashboard({ update: candidate('6.3.0-rc.2') })
      const opener = await screen.findByRole('button', { name: 'Restart to update' })
      await user.click(opener)
      const dialog = await screen.findByRole('alertdialog')
      if (close === 'Escape') await user.keyboard('{Escape}')
      else await user.click(within(dialog).getByRole('button', { name: 'Cancel' }))
      await waitFor(() => expect(opener).toHaveFocus())
    })

    it('focuses Check for updates when immediate approval closes Settings', async () => {
      const { user } = await renderDashboard({ update: candidate('6.3.0-rc.2') })
      await user.click(await screen.findByRole('button', { name: 'Settings' }))
      const settings = await screen.findByRole('dialog', { name: 'Settings' })
      await user.click(within(settings).getByRole('tab', { name: 'Schedule' }))
      await user.click(within(settings).getByRole('button', { name: 'Apply now' }))
      await screen.findByRole('alertdialog')
      await user.keyboard('{Escape}')
      await waitFor(() => expect(button('Check for updates')).toHaveFocus())
    })

    it('installs a release candidate only after confirmation', async () => {
      const applyUpdate = vi.spyOn(systemApi, 'applyUpdate').mockResolvedValue({ queued: false, mode: 'normal' })
      const { user } = await renderDashboard({ update: candidate('6.3.0-rc.2') })

      await user.click(await screen.findByRole('button', { name: 'Restart to update' }))
      const dialog = await screen.findByRole('alertdialog', { name: 'Install release candidate v6.3.0-rc.2?' })
      expect(dialog).toHaveTextContent('Rollback restores the program only, not the database.')
      expect(applyUpdate).not.toHaveBeenCalled()
      await user.click(within(dialog).getByRole('button', { name: 'Cancel' }))
      expect(applyUpdate).not.toHaveBeenCalled()

      await user.click(button('Restart to update'))
      await user.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'Restart to update' }))
      await waitFor(() => expect(applyUpdate).toHaveBeenCalledExactlyOnceWith('6.3.0-rc.2'))
      await waitFor(() => expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument())
    })

    it.each([
      { trigger: 'Restart to update', confirm: 'Restart to update', method: 'applyUpdate' as const },
      { trigger: 'Force update now', confirm: 'Force update', method: 'applyForceUpdate' as const },
    ])('$trigger approves the version that was shown, not one found meanwhile', async ({ trigger, confirm, method }) => {
      const send = vi.spyOn(systemApi, method).mockRejectedValue(new Error('v6.3.0-rc.3 is now available'))
      const { user, getSystem } = await renderDashboard({ update: candidate('6.3.0-rc.2') })
      await user.click(await screen.findByRole('button', { name: trigger }))
      const dialog = await screen.findByRole('alertdialog')
      expect(dialog).toHaveTextContent('v6.3.0-rc.2')

      getSystem.mockResolvedValue(systemInfo(candidate('6.3.0-rc.3')))
      act(() => { FakeWebSocket.latest().receive(JSON.stringify({ changed: 'system' })) })
      expect(await screen.findByText('Update available: v6.3.0-rc.3')).toBeInTheDocument()
      expect(dialog).toHaveTextContent('v6.3.0-rc.2')
      await user.click(within(dialog).getByRole('button', { name: confirm }))
      expect(send).toHaveBeenCalledExactlyOnceWith('6.3.0-rc.2')
      expect(await screen.findByText('v6.3.0-rc.3 is now available')).toBeInTheDocument()
    })

    it('schedules a release candidate only after confirmation', async () => {
      const createSchedule = vi.spyOn(systemApi, 'createSchedule').mockResolvedValue({
        schedule: { mode: 'idle', scheduled_by: 'admin', target_version: '6.3.0-rc.2', created_at: '2026-10-01T00:00:00Z' },
      })
      const { user } = await renderDashboard({ update: candidate('6.3.0-rc.2') })
      await user.click(await screen.findByRole('button', { name: 'Settings' }))
      const settings = await screen.findByRole('dialog', { name: 'Settings' })
      await user.click(within(settings).getByRole('tab', { name: 'Schedule' }))
      await user.click(within(settings).getByRole('radio', { name: 'When idle (in_flight = 0)' }))
      await user.click(within(settings).getByRole('button', { name: 'Schedule' }))

      const title = 'Schedule release candidate v6.3.0-rc.2?'
      const dialog = await screen.findByRole('alertdialog', { name: title })
      expect(dialog).toHaveTextContent('Rollback restores the program only, not the database.')
      await user.click(within(dialog).getByRole('button', { name: 'Cancel' }))
      expect(createSchedule).not.toHaveBeenCalled()
      await waitFor(() => expect(button('Schedule')).toHaveFocus())

      await user.click(await screen.findByRole('button', { name: 'Schedule' }))
      await user.click(within(await screen.findByRole('alertdialog', { name: title })).getByRole('button', { name: 'Schedule' }))
      expect(createSchedule)
        .toHaveBeenCalledExactlyOnceWith({ mode: 'idle', scheduled_at: undefined, version: '6.3.0-rc.2' })
      expect(await screen.findByText('Schedule created')).toBeInTheDocument()
      await waitFor(() => expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument())
      expect(screen.queryByRole('dialog')).not.toBeInTheDocument()
    })

    it('says before a rollback that the database is not restored', async () => {
      const { user } = await renderDashboard({ system: { rollback_available: true } })
      await user.click(await screen.findByRole('button', { name: 'Rollback to previous version' }))
      expect(await screen.findByRole('alertdialog'))
        .toHaveTextContent('Rollback restores the program only, not the database.')
    })

    it('reports a failed apply', async () => {
      vi.spyOn(systemApi, 'applyUpdate').mockRejectedValue(new Error('another update is running'))
      const { user } = await renderDashboard({ update: available({ payload: 'not_ready' }) })

      await user.click(await screen.findByRole('button', { name: 'Restart to update' }))

      expect(await screen.findByText('Failed to apply update')).toBeInTheDocument()
      expect(screen.getByText('another update is running')).toBeInTheDocument()
    })

    it('forces the update only after confirmation', async () => {
      const applyForceUpdate = vi
        .spyOn(systemApi, 'applyForceUpdate')
        .mockResolvedValue({ queued: false, mode: 'force', dropped_in_flight: 2 })
      const { user } = await renderDashboard({
        update: available({ payload: 'ready', kind: 'portable' }),
      })

      await user.click(await screen.findByRole('button', { name: 'Force update now' }))
      const dialog = await screen.findByRole('alertdialog', { name: 'Force update now?' })
      expect(applyForceUpdate).not.toHaveBeenCalled()

      await user.click(within(dialog).getByRole('button', { name: 'Force update' }))

      expect(applyForceUpdate).toHaveBeenCalledExactlyOnceWith('6.3.0')
      expect(await screen.findByText('Force update started')).toBeInTheDocument()
      expect(screen.getByText('2 in-flight request(s) were terminated.')).toBeInTheDocument()
      await waitFor(() => expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument())
    })

    it('does not force the update when the confirmation is cancelled', async () => {
      const applyForceUpdate = vi.spyOn(systemApi, 'applyForceUpdate')
      const { user } = await renderDashboard({
        update: available({ payload: 'ready', kind: 'portable' }),
      })

      await user.click(await screen.findByRole('button', { name: 'Force update now' }))
      const dialog = await screen.findByRole('alertdialog')
      await user.click(within(dialog).getByRole('button', { name: 'Cancel' }))

      await waitFor(() => expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument())
      expect(applyForceUpdate).not.toHaveBeenCalled()
    })

    it('rolls back to the previous version after confirmation', async () => {
      const rollback = vi.spyOn(systemApi, 'rollback').mockResolvedValue({ rolling_back: true })
      const { user } = await renderDashboard({
        update: upToDate,
        system: { rollback_available: true },
      })

      await user.click(await screen.findByRole('button', { name: 'Rollback to previous version' }))
      const dialog = await screen.findByRole('alertdialog', { name: 'Rollback to previous version?' })
      expect(rollback).not.toHaveBeenCalled()

      await user.click(within(dialog).getByRole('button', { name: 'Rollback' }))

      expect(rollback).toHaveBeenCalledOnce()
      expect(await screen.findByText('Rolling back')).toBeInTheDocument()
    })

    it('shows the pending schedule and cancels it', async () => {
      const cancelSchedule = vi.spyOn(systemApi, 'cancelSchedule').mockResolvedValue({ cancelled: true })
      const { user } = await renderDashboard({
        update: available({ payload: 'ready', kind: 'portable' }),
        system: {
          schedule: {
            mode: 'idle',
            scheduled_by: 'admin',
            target_version: '6.3.0',
            created_at: '2026-10-01T00:00:00Z',
          },
        },
      })

      const schedule = await screen.findByText(/Scheduled by admin \(idle\)/)
      await user.click(within(schedule).getByRole('button', { name: 'Cancel' }))

      expect(cancelSchedule).toHaveBeenCalledOnce()
      expect(await screen.findByText('Schedule cancelled')).toBeInTheDocument()
    })

    it('schedules the update for when the load balancer is idle', async () => {
      const createSchedule = vi.spyOn(systemApi, 'createSchedule').mockResolvedValue({
        schedule: {
          mode: 'idle',
          scheduled_by: 'admin',
          target_version: '6.3.0',
          created_at: '2026-10-01T00:00:00Z',
        },
      })
      const { user } = await renderDashboard({ update: available({ payload: 'ready', kind: 'portable' }) })

      await user.click(await screen.findByRole('button', { name: 'Settings' }))
      const dialog = await screen.findByRole('dialog', { name: 'Settings' })
      expect(
        within(dialog)
          .getAllByRole('tab')
          .map((tab) => tab.textContent),
      ).toEqual(['Auth', 'Schedule', 'History'])

      await user.click(within(dialog).getByRole('tab', { name: 'Schedule' }))
      await user.click(within(dialog).getByRole('radio', { name: 'When idle (in_flight = 0)' }))
      await user.click(within(dialog).getByRole('button', { name: 'Schedule' }))

      expect(createSchedule).toHaveBeenCalledExactlyOnceWith({ mode: 'idle', scheduled_at: undefined, version: '6.3.0' })
      expect(await screen.findByText('Schedule created')).toBeInTheDocument()
      await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
    })

    it('sends an immediate update from Settings only once', async () => {
      let respond = (_: Awaited<ReturnType<typeof systemApi.applyUpdate>>) => {}
      const applyUpdate = vi
        .spyOn(systemApi, 'applyUpdate')
        .mockImplementation(() => new Promise((resolve) => { respond = resolve }))
      const { user } = await renderDashboard({ update: available({ payload: 'ready', kind: 'portable' }) })

      await user.click(await screen.findByRole('button', { name: 'Settings' }))
      const dialog = await screen.findByRole('dialog', { name: 'Settings' })
      await user.click(within(dialog).getByRole('tab', { name: 'Schedule' }))
      const submit = within(dialog).getByRole('button', { name: 'Apply now' })
      await user.click(submit)

      expect(submit).toBeDisabled()
      await user.click(submit)
      expect(applyUpdate).toHaveBeenCalledExactlyOnceWith('6.3.0')

      await act(async () => { respond({ queued: false, mode: 'normal' }) })
      await waitFor(() => expect(screen.queryByRole('dialog')).not.toBeInTheDocument())
    })

    it('requires a time before a scheduled update can be created', async () => {
      const { user } = await renderDashboard({ update: available({ payload: 'ready', kind: 'portable' }) })

      await user.click(await screen.findByRole('button', { name: 'Settings' }))
      const dialog = await screen.findByRole('dialog', { name: 'Settings' })
      await user.click(within(dialog).getByRole('tab', { name: 'Schedule' }))
      expect(within(dialog).getByRole('button', { name: 'Apply now' })).toBeEnabled()

      await user.click(within(dialog).getByRole('radio', { name: 'Scheduled time' }))

      expect(within(dialog).getByRole('button', { name: 'Schedule' })).toBeDisabled()
    })

    it('explains that the update history is not available yet', async () => {
      const { user } = await renderDashboard({ update: upToDate })

      await user.click(await screen.findByRole('button', { name: 'Settings' }))
      const dialog = await screen.findByRole('dialog', { name: 'Settings' })
      await user.click(within(dialog).getByRole('tab', { name: 'History' }))

      expect(
        within(dialog).getByText('Update history will be available after the first update completes.'),
      ).toBeInTheDocument()
    })

    it('fetches protected update history only after Settings opens', async () => {
      const { user, getUpdateHistory } = await renderDashboard({ update: upToDate })
      expect(getUpdateHistory).not.toHaveBeenCalled()

      await user.click(await screen.findByRole('button', { name: 'Settings' }))

      await waitFor(() => expect(getUpdateHistory).toHaveBeenCalledOnce())
    })

    it('shows loading while protected update history is being fetched', async () => {
      const response = deferred<{ history: HistoryEntry[] }>()
      const { user, getUpdateHistory } = await renderDashboard({ update: upToDate })
      getUpdateHistory.mockReturnValue(response.promise)
      await user.click(await screen.findByRole('button', { name: 'Settings' }))
      const dialog = await screen.findByRole('dialog', { name: 'Settings' })
      await user.click(within(dialog).getByRole('tab', { name: 'History' }))

      expect(within(dialog).getByText('Loading update history...')).toBeInTheDocument()
      expect(within(dialog).queryByText('Update history will be available after the first update completes.')).not.toBeInTheDocument()

      await act(async () => { response.resolve({ history: [] }) })
      expect(await within(dialog).findByText('Update history will be available after the first update completes.')).toBeInTheDocument()
    })

    it('reports a history fetch failure instead of an empty history', async () => {
      const { user, getUpdateHistory } = await renderDashboard({ update: upToDate })
      getUpdateHistory.mockRejectedValue(new Error('history unavailable'))
      await user.click(await screen.findByRole('button', { name: 'Settings' }))
      const dialog = await screen.findByRole('dialog', { name: 'Settings' })
      await user.click(within(dialog).getByRole('tab', { name: 'History' }))

      expect(await within(dialog).findByRole('alert')).toHaveTextContent('Failed to load update history: history unavailable')
      expect(within(dialog).queryByText('Update history will be available after the first update completes.')).not.toBeInTheDocument()
    })

    it('shows update history newest first with the failure reason and rollback', async () => {
      const { user } = await renderDashboard({
        update: upToDate,
        history: [
          { kind: 'applied', version: '6.2.0', timestamp: '2026-09-29T00:00:00Z' },
          { kind: 'failed', version: '6.3.0', message: 'Administrator privileges are required. Run the installer on the server.', timestamp: '2026-10-01T00:00:00Z' },
          { kind: 'rollback', version: '6.2.0', timestamp: '2026-09-30T00:00:00Z' },
        ],
      })
      await user.click(await screen.findByRole('button', { name: 'Settings' }))
      const dialog = await screen.findByRole('dialog', { name: 'Settings' })
      await user.click(within(dialog).getByRole('tab', { name: 'History' }))

      const history = within(dialog).getByRole('list', { name: 'Update history' })
      const entries = within(history).getAllByRole('listitem')
      expect(entries.map((entry) => within(entry).getByText(/^(Failed|Rolled back|Applied)$/).textContent))
        .toEqual(['Failed', 'Rolled back', 'Applied'])
      expect(within(entries[0]).getByText('v6.3.0')).toBeInTheDocument()
      expect(within(entries[0]).getByText('Administrator privileges are required. Run the installer on the server.')).toBeInTheDocument()
      expect(entries.map((entry) => entry.querySelector('time')?.dateTime)).toEqual([
        '2026-10-01T00:00:00Z', '2026-09-30T00:00:00Z', '2026-09-29T00:00:00Z',
      ])
      expect(within(dialog).queryByText('Update history will be available after the first update completes.'))
        .not.toBeInTheDocument()
    })
  })
})
