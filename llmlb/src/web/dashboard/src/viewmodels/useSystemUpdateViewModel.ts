import { useState, useMemo, useEffect, useRef, type RefObject } from 'react'
import { useQuery, useQueryClient } from '@tanstack/react-query'
import { systemApi, type CreateScheduleRequest, type SystemInfo, type UpdateState, type ScheduleInfo, type HistoryEntry } from '@/lib/api/system'
import { queryKeys } from '@/lib/queryKeys'
import { toast } from '@/hooks/use-toast'

const SYSTEM_INFO_QUERY_KEY = queryKeys.systemInfo()
const CHECK_COOLDOWN_MS = 30_000
const APPLY_MAX_WAIT_MS = 5 * 60_000

type ScheduleMode = 'immediate' | 'idle' | 'scheduled'

/** What an open confirmation approves. Fixed when it opens, so an update found meanwhile is not approved with it. */
interface Approval {
  version: string | null
  schedule?: CreateScheduleRequest
}

export interface SystemUpdateViewModel {
  isApplyingUpdate: boolean
  isApplyingForceUpdate: boolean
  isForceUpdateDialogOpen: boolean
  setIsForceUpdateDialogOpen: (open: boolean) => void
  isCheckingUpdate: boolean
  isCooldown: boolean
  isCandidateDialogOpen: boolean
  checkButtonRef: RefObject<HTMLButtonElement | null>
  onCandidateCloseAutoFocus: (event: Event) => void
  setIsCandidateDialogOpen: (open: boolean) => void
  approvalVersion: string | null
  approvalIsCandidate: boolean
  approvalIsForSchedule: boolean
  isRollbackDialogOpen: boolean
  setIsRollbackDialogOpen: (open: boolean) => void
  isRollingBack: boolean
  isSettingsOpen: boolean
  setIsSettingsOpen: (open: boolean) => void
  scheduleMode: ScheduleMode
  setScheduleMode: (mode: ScheduleMode) => void
  scheduledAt: string
  setScheduledAt: (value: string) => void
  isScheduling: boolean
  drainCountdown: string | null
  applyTimeoutCountdown: string | null
  applyTimedOut: boolean
  updateState: UpdateState['state'] | undefined
  updateLatest: string | null
  updateIsCandidate: boolean
  restartLabel: string
  applying: boolean
  showRestartButton: boolean
  showForceButton: boolean
  canApply: boolean
  canForceApply: boolean
  canCheck: boolean
  forceUpdateTitle: string | undefined
  rollbackAvailable: boolean
  title: string
  description: string
  link: string | null
  payloadHint: string | null
  downloadProgress: { downloaded_bytes: number; total_bytes: number } | null
  downloadProgressPercent: number | null
  scheduleInfo: ScheduleInfo | null | undefined
  scheduleDescription: string | null
  updateHistory: HistoryEntry[]
  isLoadingUpdateHistory: boolean
  updateHistoryError: string | null
  onCheck: () => Promise<void>
  /** Applies a stable release; asks first when the update is a release candidate. */
  onApply: () => Promise<void>
  /** Applies or schedules the release candidate that the open confirmation shows. */
  onApproveCandidate: () => Promise<void>
  onForceApply: () => Promise<void>
  onRollback: () => Promise<void>
  /** Asks first when the update is a release candidate. */
  onSchedule: () => Promise<void>
  onCancelSchedule: () => Promise<void>
}

/** `6.9.0-rc.1`. Shown in words, so that it does not rest on the version suffix alone. */
function isReleaseCandidate(version: string | null | undefined): boolean {
  return /-rc\.\d+$/.test(version ?? '')
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes}B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(0)}KB`
  return `${(bytes / (1024 * 1024)).toFixed(0)}MB`
}

function formatCountdown(targetIso: string): string | null {
  const target = new Date(targetIso).getTime()
  const now = Date.now()
  const diffSec = Math.max(0, Math.floor((target - now) / 1000))
  if (diffSec <= 0) return '0:00'
  const min = Math.floor(diffSec / 60)
  const sec = diffSec % 60
  return `${min}:${sec.toString().padStart(2, '0')}`
}

interface Countdown {
  timeoutAt: string
  text: string | null
}

interface ApplyingCountdown extends Countdown {
  key: string
  expired: boolean
}

function countdownFor(state: Countdown | null, timeoutAt: string | null): string | null {
  return timeoutAt && state?.timeoutAt === timeoutAt ? state.text : null
}

/** Update presentation, commands and timers; system changes are pulled by the data ViewModel's subscription. */
export function useSystemUpdateViewModel(systemInfo: SystemInfo | undefined, isAdmin: boolean, activeTab: string): SystemUpdateViewModel {
  const queryClient = useQueryClient()
  const [isApplyingUpdate, setIsApplyingUpdate] = useState(false)
  const [isApplyingForceUpdate, setIsApplyingForceUpdate] = useState(false)
  const [isForceUpdateDialogOpen, setIsForceUpdateDialogOpen] = useState(false)
  const [isCheckingUpdate, setIsCheckingUpdate] = useState(false)
  const [isCooldown, setIsCooldown] = useState(false)
  const [isCandidateDialogOpen, setIsCandidateDialogOpen] = useState(false)
  const candidateOpener = useRef<HTMLElement | null>(null)
  const checkButtonRef = useRef<HTMLButtonElement>(null)
  const [approval, setApproval] = useState<Approval>({ version: null })
  const [isRollbackDialogOpen, setIsRollbackDialogOpen] = useState(false)
  const [isRollingBack, setIsRollingBack] = useState(false)
  const [isSettingsOpen, setIsSettingsOpen] = useState(false)
  const [previousTab, setPreviousTab] = useState(activeTab)
  if (previousTab !== activeTab) {
    setPreviousTab(activeTab)
    setIsSettingsOpen(false)
    setIsForceUpdateDialogOpen(false)
    setIsCandidateDialogOpen(false)
    setIsRollbackDialogOpen(false)
  }

  const { data: historyData, isLoading: isLoadingUpdateHistory, error: historyError } = useQuery({
    queryKey: queryKeys.systemUpdateHistory(),
    queryFn: systemApi.getUpdateHistory,
    enabled: isAdmin && (isSettingsOpen || activeTab === 'settings'),
  })
  const updateHistoryError = historyError instanceof Error ? historyError.message : null
  const [scheduleMode, setScheduleMode] = useState<ScheduleMode>('immediate')
  const [scheduledAt, setScheduledAt] = useState('')
  const [isScheduling, setIsScheduling] = useState(false)
  // カウントダウン表示は対象の timeout_at と組で保持し、別の timeout_at に対する古い表示を出さない
  const [drainCountdownState, setDrainCountdownState] = useState<Countdown | null>(null)
  const [applyTimeoutCountdownState, setApplyTimeoutCountdownState] = useState<ApplyingCountdown | null>(null)
  // Drain timeout countdown timer
  const drainTimeoutAt =
    systemInfo?.update?.state === 'draining' ? systemInfo.update.timeout_at || null : null
  useEffect(() => {
    if (!drainTimeoutAt) return
    const tick = () =>
      setDrainCountdownState({ timeoutAt: drainTimeoutAt, text: formatCountdown(drainTimeoutAt) })
    tick()
    const timer = setInterval(tick, 1000)
    return () => clearInterval(timer)
  }, [drainTimeoutAt])
  const drainCountdown = countdownFor(drainCountdownState, drainTimeoutAt)

  const applyUpdate = systemInfo?.update?.state === 'applying' ? systemInfo.update : null
  const applyStartedAt = applyUpdate?.started_at
  const applyBackendTimeoutAt = applyUpdate?.timeout_at
  // Phase updates and repeated polls must not extend this wait. Older servers
  // omit timestamps, so anchor their deadline when Applying is first received.
  const applyKey = applyUpdate
    ? `${applyUpdate.latest}:${applyUpdate.method}:${applyStartedAt ?? ''}:${applyBackendTimeoutAt ?? ''}`
    : null
  useEffect(() => {
    if (!applyKey) return
    const deadlines = [Date.now() + APPLY_MAX_WAIT_MS]
    if (applyStartedAt && Number.isFinite(Date.parse(applyStartedAt))) {
      deadlines.push(Date.parse(applyStartedAt) + APPLY_MAX_WAIT_MS)
    }
    if (applyBackendTimeoutAt && Number.isFinite(Date.parse(applyBackendTimeoutAt))) {
      deadlines.push(Date.parse(applyBackendTimeoutAt))
    }
    const deadline = Math.min(...deadlines)
    const timeoutAt = new Date(deadline).toISOString()
    const tick = () => setApplyTimeoutCountdownState({
      key: applyKey,
      timeoutAt,
      text: formatCountdown(timeoutAt),
      expired: Date.now() >= deadline,
    })
    tick()
    if (Date.now() >= deadline) return
    const timer = setInterval(() => {
      tick()
      if (Date.now() >= deadline) clearInterval(timer)
    }, 1000)
    return () => clearInterval(timer)
  }, [applyKey, applyStartedAt, applyBackendTimeoutAt])
  const currentApplyCountdown = applyTimeoutCountdownState?.key === applyKey ? applyTimeoutCountdownState : null
  const applyTimedOut = currentApplyCountdown?.expired === true
  const applyTimeoutCountdown = applyTimedOut ? null : currentApplyCountdown?.text ?? null
  const updateHistory = useMemo(() => [...(historyData?.history ?? [])]
    .sort((a, b) => Date.parse(b.timestamp) - Date.parse(a.timestamp)), [historyData?.history])

  // Update check cooldown: re-enable the check button CHECK_COOLDOWN_MS after the last check
  useEffect(() => {
    if (!isCooldown) return
    const timer = setTimeout(() => setIsCooldown(false), CHECK_COOLDOWN_MS)
    return () => clearTimeout(timer)
  }, [isCooldown])

  const updateBanner = useMemo(() => {
    const update = systemInfo?.update as UpdateState | undefined
    const updateState = update?.state
    const hasAvailableUpdate = updateState === 'available'
    const isPayloadReady =
      hasAvailableUpdate && update?.payload?.payload === 'ready'
    const failedHasUpdateCandidate = updateState === 'failed' && Boolean(update?.latest)
    const canApply = isAdmin && (updateState === 'available' || failedHasUpdateCandidate)
    const applying = updateState === 'draining' || (updateState === 'applying' && !applyTimedOut)
    const showRestartButton = updateState === 'available' || failedHasUpdateCandidate || applying
    const showForceButton = hasAvailableUpdate
    const canForceApply = isAdmin && isPayloadReady && !applying
    const canCheck = isAdmin && !applying && !isCooldown
    const forceUpdateTitle = !isAdmin
      ? 'Admin role is required'
      : applying
        ? 'Update is in progress'
        : !hasAvailableUpdate
          ? 'No update is available'
        : isPayloadReady
          ? undefined
          : 'Update payload is still preparing'

    const rollbackAvailable = systemInfo?.rollback_available === true
    const scheduleInfo = systemInfo?.schedule as ScheduleInfo | null | undefined

    const updateLatest = update && 'latest' in update ? update.latest ?? null : null
    const updateIsCandidate = isReleaseCandidate(updateLatest)

    let title = 'Update'
    let description = 'Update status unavailable'
    let link: string | null = null
    let payloadHint: string | null = null
    let downloadProgress: { downloaded_bytes: number; total_bytes: number } | null = null

    if (updateState === 'available' && update) {
      title = `Update available: v${update.latest}`
      description = `Current: v${update.current}`
      link = update.release_url
      if (update.payload?.payload === 'downloading') {
        const dl = update.payload
        if (dl.downloaded_bytes != null && dl.total_bytes != null && dl.total_bytes > 0) {
          downloadProgress = {
            downloaded_bytes: dl.downloaded_bytes,
            total_bytes: dl.total_bytes,
          }
          const pct = Math.round((dl.downloaded_bytes / dl.total_bytes) * 100)
          payloadHint = `Downloading: ${formatBytes(dl.downloaded_bytes)} / ${formatBytes(dl.total_bytes)} (${pct}%)`
        } else {
          payloadHint = 'Downloading...'
        }
      } else if (update.payload?.payload === 'ready') {
        payloadHint = 'Ready'
      } else if (update.payload?.payload === 'error') {
        payloadHint = 'Download failed'
      } else {
        payloadHint = 'Preparing...'
      }
    } else if (updateState === 'up_to_date' && update) {
      title = 'Up to date'
      const checkedAt = update.checked_at ?? null
      if (checkedAt) {
        const asDate = new Date(checkedAt)
        description = `Last checked: ${Number.isNaN(asDate.valueOf()) ? checkedAt : asDate.toLocaleString()}`
      } else {
        description = 'Last checked: unknown'
      }
    } else if (updateState === 'draining' && update) {
      title = `Updating to v${update.latest}`
      description = `Waiting for in-flight requests: ${update.in_flight}`
    } else if (updateState === 'applying' && update) {
      title = applyTimedOut ? 'Update needs attention' : `Applying update: v${update.latest}`
      description = applyTimedOut
        ? 'Check the server: llmlb has not confirmed the update completed. Review the helper log under ~/.llmlb/updates, then manually run the installer on the server if needed.'
        : update.phase_message ?? 'Restarting...'
    } else if (updateState === 'failed' && update) {
      title = 'Update failed'
      description = update.message
      link = update.release_url || null
    }

    const onCheck = async () => {
      setIsCheckingUpdate(true)
      setIsCooldown(true)
      const previousUpdate = queryClient.getQueryData<SystemInfo>(SYSTEM_INFO_QUERY_KEY)?.update
      try {
        const { update } = await systemApi.checkUpdate()
        const currentSystemInfo = queryClient.getQueryData<SystemInfo>(SYSTEM_INFO_QUERY_KEY)
        if (currentSystemInfo) {
          // A system notification may already have fetched newer download progress.
          if (currentSystemInfo.update === previousUpdate) {
            queryClient.setQueryData<SystemInfo>(SYSTEM_INFO_QUERY_KEY, {
              ...currentSystemInfo,
              update,
            })
          }
        } else {
          const freshSystemInfo = await systemApi.getSystem()
          // This GET is newer than the check snapshot; retain any intervening pull too.
          queryClient.setQueryData<SystemInfo>(SYSTEM_INFO_QUERY_KEY,
            (current) => current ?? freshSystemInfo,
          )
        }
        toast({
          title: 'Checked for updates',
        })
      } catch (e) {
        toast({
          title: 'Update check failed',
          description: e instanceof Error ? e.message : String(e),
          variant: 'destructive',
        })
      } finally {
        setIsCheckingUpdate(false)
      }
    }

    const applyNow = async (version: string | null) => {
      setIsApplyingUpdate(true)
      try {
        const result = await systemApi.applyUpdate(version)
        if (result.queued) {
          toast({
            title: 'Update queued',
            description: 'llmlb will restart after in-flight requests complete.',
          })
        } else {
          toast({
            title: 'Applying update',
            description: 'llmlb is restarting now.',
          })
        }
      } catch (e) {
        toast({
          title: 'Failed to apply update',
          description: e instanceof Error ? e.message : String(e),
          variant: 'destructive',
        })
      } finally {
        setIsApplyingUpdate(false)
      }
    }

    const createSchedule = async (request: CreateScheduleRequest) => {
      setIsScheduling(true)
      try {
        await systemApi.createSchedule(request)
        toast({ title: 'Schedule created' })
        setIsSettingsOpen(false)
      } catch (e) {
        toast({
          title: 'Failed to create schedule',
          description: e instanceof Error ? e.message : String(e),
          variant: 'destructive',
        })
      } finally {
        setIsScheduling(false)
      }
    }

    const approve = async ({ version, schedule }: Approval) => {
      if (schedule) await createSchedule(schedule)
      else await applyNow(version)
    }

    const requestApproval = async (requested: Approval) => {
      if (updateIsCandidate) {
        const opener = document.activeElement
        candidateOpener.current = opener instanceof HTMLElement ? opener : null
        setApproval(requested)
        setIsCandidateDialogOpen(true)
      } else {
        await approve(requested)
      }
    }

    const onApply = () => requestApproval({ version: updateLatest })

    const onApproveCandidate = async () => {
      await approve(approval)
      setIsCandidateDialogOpen(false)
    }

    const onForceApply = async () => {
      setIsApplyingForceUpdate(true)
      try {
        const result = await systemApi.applyForceUpdate(approval.version)
        toast({
          title: 'Force update started',
          description:
            result.dropped_in_flight > 0
              ? `${result.dropped_in_flight} in-flight request(s) were terminated.`
              : 'No in-flight requests were active.',
        })
        setIsForceUpdateDialogOpen(false)
      } catch (e) {
        toast({
          title: 'Failed to force update',
          description: e instanceof Error ? e.message : String(e),
          variant: 'destructive',
        })
      } finally {
        setIsApplyingForceUpdate(false)
      }
    }

    const onRollback = async () => {
      setIsRollingBack(true)
      try {
        await systemApi.rollback()
        toast({
          title: 'Rolling back',
          description: 'Restoring previous version and restarting...',
        })
        setIsRollbackDialogOpen(false)
      } catch (e) {
        toast({
          title: 'Rollback failed',
          description: e instanceof Error ? e.message : String(e),
          variant: 'destructive',
        })
      } finally {
        setIsRollingBack(false)
      }
    }

    const onSchedule = async () => {
      if (scheduleMode === 'immediate') {
        await onApply()
        setIsSettingsOpen(false)
      } else {
        const scheduled_at = scheduleMode === 'scheduled' ? scheduledAt : undefined
        await requestApproval({
          version: updateLatest,
          schedule: { mode: scheduleMode, scheduled_at, version: updateLatest },
        })
      }
    }

    const onCancelSchedule = async () => {
      try {
        await systemApi.cancelSchedule()
        toast({ title: 'Schedule cancelled' })
      } catch (e) {
        toast({
          title: 'Failed to cancel schedule',
          description: e instanceof Error ? e.message : String(e),
          variant: 'destructive',
        })
      }
    }

    return {
      updateState, applying, showRestartButton, showForceButton, canApply, canForceApply,
      canCheck, forceUpdateTitle, rollbackAvailable, title, description, link, payloadHint,
      downloadProgress, onCheck, onApply, onApproveCandidate, onForceApply, onRollback, onSchedule, onCancelSchedule,
      scheduleInfo,
      updateLatest,
      updateIsCandidate,
      restartLabel: update?.state === 'draining'
        ? `Waiting to update... (${update.in_flight})`
        : update?.state === 'applying' ? 'Applying update...' : 'Restart to update',
      downloadProgressPercent: downloadProgress
        ? Math.round(downloadProgress.downloaded_bytes / downloadProgress.total_bytes * 100)
        : null,
      scheduleDescription: scheduleInfo
        ? `Scheduled by ${scheduleInfo.scheduled_by} (${scheduleInfo.mode})${scheduleInfo.scheduled_at ? ` at ${new Date(scheduleInfo.scheduled_at).toLocaleString()}` : ''}`
        : null,
    }
  }, [
    systemInfo?.update,
    systemInfo?.rollback_available,
    systemInfo?.schedule,
    isCooldown,
    applyTimedOut,
    scheduleMode,
    scheduledAt,
    approval,
    queryClient,
    isAdmin,
  ])

  return {
    ...updateBanner,
    isApplyingUpdate, isApplyingForceUpdate, isForceUpdateDialogOpen,
    setIsForceUpdateDialogOpen: (open: boolean) => {
      if (open) setApproval({ version: updateBanner.updateLatest })
      setIsForceUpdateDialogOpen(open)
    },
    isCandidateDialogOpen, setIsCandidateDialogOpen,
    checkButtonRef,
    onCandidateCloseAutoFocus: (event) => {
      event.preventDefault()
      const opener = candidateOpener.current
      candidateOpener.current = null
      // Immediate updates close Settings and unmount the original button.
      opener?.focus()
      if (!opener || document.activeElement !== opener || opener === document.body) {
        checkButtonRef.current?.focus()
      }
    },
    approvalVersion: approval.version,
    approvalIsCandidate: isReleaseCandidate(approval.version),
    approvalIsForSchedule: approval.schedule !== undefined,
    isCheckingUpdate, isCooldown, isRollbackDialogOpen, setIsRollbackDialogOpen, isRollingBack,
    isSettingsOpen, setIsSettingsOpen, scheduleMode, setScheduleMode, scheduledAt, setScheduledAt,
    isScheduling, drainCountdown, applyTimeoutCountdown, applyTimedOut, updateHistory,
    isLoadingUpdateHistory, updateHistoryError,
  }
}
