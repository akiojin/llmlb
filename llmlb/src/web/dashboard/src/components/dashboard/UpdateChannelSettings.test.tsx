import { screen, waitFor } from '@testing-library/react'
import { useQuery } from '@tanstack/react-query'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { ApiError, systemApi, type SystemInfo, type UpdateState } from '@/lib/api'
import { queryKeys } from '@/lib/queryKeys'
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

  it('replaces the previous candidate even if the refresh after saving fails', async () => {
    vi.spyOn(systemApi, 'getUpdateChannel').mockResolvedValue({ channel: 'release_candidates' })
    type Saved = Awaited<ReturnType<typeof systemApi.setUpdateChannel>>
    let finishSave: (saved: Saved) => void = () => {}
    vi.spyOn(systemApi, 'setUpdateChannel')
      .mockReturnValue(new Promise<Saved>(resolve => { finishSave = resolve }))
    const system: SystemInfo = {
      version: '6.8.0', pid: 1, in_flight: 0,
      update: { state: 'failed', latest: '6.9.0-rc.1', message: 'old', failed_at: '2026-12-24T00:00:00Z' },
    }
    const getSystem = vi.spyOn(systemApi, 'getSystem').mockResolvedValueOnce(system)
      .mockResolvedValueOnce({ ...system, update: { ...system.update, message: 'still old' } as SystemInfo['update'] })
      .mockRejectedValue(new Error('offline'))
    function State() {
      const { data, refetch } = useQuery({ queryKey: queryKeys.systemInfo(), queryFn: systemApi.getSystem })
      return <button onClick={() => refetch()}>state: {data?.update.state}</button>
    }
    const user = userEvent.setup()
    renderWithProviders(<><State /><UpdateChannelSettings /></>)
    expect(await screen.findByText('state: failed')).toBeInTheDocument()

    await user.click(await screen.findByRole('radio', { name: stable }))
    await user.click(screen.getByRole('button', { name: 'Save update channel' }))
    // A refresh that ends while the save is running still brings the previous candidate.
    await user.click(screen.getByText('state: failed'))
    await waitFor(() => expect(getSystem).toHaveBeenCalledTimes(2))
    finishSave({ channel: 'stable', update: { state: 'up_to_date', checked_at: null } })
    expect(await screen.findByText('state: up_to_date')).toBeInTheDocument()
    await waitFor(() => expect(getSystem).toHaveBeenCalledTimes(3))
    expect(screen.getByText('state: up_to_date')).toBeInTheDocument()
  })

  const candidate = {
    state: 'available', current: '6.8.0', latest: '6.9.0', release_url: '', checked_at: '2026-12-24T00:00:00Z',
    payload: { payload: 'ready', kind: null },
  } as const
  const [before, after] = ['2026-12-23T00:00:00Z', '2026-12-24T00:00:01Z']
  it.each<[string, UpdateState, 'fetched' | 'saved']>([
    ['keeps progress from the same check', candidate, 'fetched'],
    ['keeps progress from a later check', { ...candidate, checked_at: after }, 'fetched'],
    ['keeps a newer version from a later check', { ...candidate, latest: '6.9.1', checked_at: after }, 'fetched'],
    ['keeps an update that started after the switch',
      { state: 'applying', latest: '6.9.0', method: 'portable_replace', started_at: after }, 'fetched'],
    ['keeps a drain that started after the switch',
      { state: 'draining', latest: '6.9.0', in_flight: 1, requested_at: after, timeout_at: after }, 'fetched'],
    ['drops what an earlier check found, even if the version is the same',
      { ...candidate, checked_at: before }, 'saved'],
    ['drops a failure from before the switch',
      { state: 'failed', latest: '6.9.0', message: 'old', failed_at: before }, 'saved'],
  ])('%s, fetched during the save', async (_name, fetched, shown) => {
    vi.spyOn(systemApi, 'getUpdateChannel').mockResolvedValue({ channel: 'stable' })
    type Saved = Awaited<ReturnType<typeof systemApi.setUpdateChannel>>
    let finishSave: (saved: Saved) => void = () => {}
    const set = vi.spyOn(systemApi, 'setUpdateChannel')
      .mockReturnValue(new Promise<Saved>(resolve => { finishSave = resolve }))
    const system = { version: '6.8.0', pid: 1, in_flight: 0 }
    const getSystem = vi.spyOn(systemApi, 'getSystem')
      .mockResolvedValueOnce({ ...system, update: { state: 'up_to_date', checked_at: null } })
      .mockResolvedValueOnce({ ...system, update: fetched })
      .mockRejectedValue(new Error('offline'))
    function State() {
      const { data, refetch } = useQuery({ queryKey: queryKeys.systemInfo(), queryFn: systemApi.getSystem })
      return <button onClick={() => refetch()}>{JSON.stringify(data?.update)}</button>
    }
    const user = userEvent.setup()
    renderWithProviders(<><State /><UpdateChannelSettings /></>)
    await user.click(await screen.findByRole('radio', { name: candidates }))
    await user.click(screen.getByRole('button', { name: 'Save update channel' }))
    await waitFor(() => expect(set).toHaveBeenCalledOnce())
    await user.click(screen.getByText(/up_to_date/))
    expect(await screen.findByText(JSON.stringify(fetched))).toBeInTheDocument()

    const saved: UpdateState = { ...candidate, payload: { payload: 'not_ready' } }
    finishSave({ channel: 'release_candidates', update: saved })
    await waitFor(() => expect(getSystem).toHaveBeenCalledTimes(3))
    expect(screen.getByText(JSON.stringify(shown === 'saved' ? saved : fetched))).toBeInTheDocument()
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
