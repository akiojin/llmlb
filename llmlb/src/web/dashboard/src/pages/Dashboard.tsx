import { Organizations } from '@/components/dashboard/Organizations'
import { useDashboardViewModel } from '@/viewmodels/useDashboardViewModel'
import { Header } from '@/components/dashboard/Header'
import { OperationsOverview } from '@/components/dashboard/OperationsOverview'
import { EndpointTable } from '@/components/dashboard/EndpointTable'
import { ModelsTable } from '@/components/dashboard/ModelsTable'
import { RequestHistoryTable } from '@/components/dashboard/RequestHistoryTable'
import { LogViewer } from '@/components/dashboard/LogViewer'
import { TokenStatsSection } from '@/components/dashboard/TokenStatsSection'
import { ClientsTab } from '@/components/dashboard/ClientsTab'
import { Button } from '@/components/ui/button'
import { Progress } from '@/components/ui/progress'
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  AlertDialogTrigger,
} from '@/components/ui/alert-dialog'
import {
  Dialog,
  DialogContent,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
  DialogDescription,
} from '@/components/ui/dialog'
import { Badge } from '@/components/ui/badge'
import { Navigation } from '@/components/dashboard/Navigation'
import { NotificationSettings } from '@/components/notifications/NotificationSettings'
import { UpdateChannelSettings } from '@/components/dashboard/UpdateChannelSettings'
import { PublicUrlSettings } from '@/components/notifications/PublicUrlSettings'
import { ApiKeyModal } from '@/components/api-keys/ApiKeyModal'
import { OrganizationKeys } from '@/components/api-keys/OrganizationKeys'
import { UserModal } from '@/components/users/UserModal'
import AuditLogPage from './AuditLog'
import { Tabs, TabsContent, TabsList, TabsTrigger } from '@/components/ui/tabs'
import { Label } from '@/components/ui/label'
import { Input } from '@/components/ui/input'
import {
  AlertCircle,
  AlertTriangle,
  History,
  ArrowUpCircle,
  ExternalLink,
  Loader2,
  RefreshCcw,
  Undo2,
  Calendar,
  Clock,
  Zap,
  ShieldCheck,
  Settings,
} from 'lucide-react'

const ROLLBACK_LIMIT =
  'Rollback restores the program only, not the database. The previous version does not start if the update changed the database, so back up the database before updating.'

export default function Dashboard() {
  const {
    user, isViewer, isAdmin, hasKeys, data, isLoading, error, errorMessage, refetch,
    isLoadingHistory, endpointsData, isLoadingEndpoints, endpointsKnown, lastRefreshed, fetchTimeMs,
    systemVersion, viewerModels, isLoadingViewerModels, refetchViewerModels,
    modelsView, setModelsView, historyItems, activeTab, updateBanner: update,
    activityData, retryActivity, activityUpdatedAt, activityStatus, activityConnectionStatus, activityByEndpoint, todayRequests,
  } = useDashboardViewModel()
  const {
    isApplyingUpdate, isApplyingForceUpdate, isForceUpdateDialogOpen, setIsForceUpdateDialogOpen,
    isCandidateDialogOpen, setIsCandidateDialogOpen,
    checkButtonRef, onCandidateCloseAutoFocus,
    approvalVersion, approvalIsCandidate, approvalIsForSchedule,
    isCheckingUpdate, isCooldown, isRollbackDialogOpen, setIsRollbackDialogOpen, isRollingBack,
    isSettingsOpen, setIsSettingsOpen, scheduleMode, setScheduleMode, scheduledAt, setScheduledAt,
    isScheduling, drainCountdown, applyTimeoutCountdown, applyTimedOut, updateHistory,
    isLoadingUpdateHistory, updateHistoryError,
    updateState, applying, showRestartButton, showForceButton, canApply, canForceApply,
    updateIsCandidate, onApproveCandidate,
    canCheck, forceUpdateTitle, rollbackAvailable, title, description, link, payloadHint,
    downloadProgress, onCheck, onApply, onForceApply, onRollback, onSchedule, onCancelSchedule,
    scheduleInfo, scheduleDescription, downloadProgressPercent, restartLabel,
  } = update

  const settings = (
    <Tabs defaultValue="authentication">
      <TabsList className="grid w-full grid-cols-3">
        <TabsTrigger value="authentication">
          <ShieldCheck className="mr-1.5 h-3.5 w-3.5" />
          Auth
        </TabsTrigger>
        <TabsTrigger value="schedule">
          <Calendar className="mr-1.5 h-3.5 w-3.5" />
          Schedule
        </TabsTrigger>
        <TabsTrigger value="history">
          <History className="mr-1.5 h-3.5 w-3.5" />
          History
        </TabsTrigger>
      </TabsList>

      <TabsContent value="authentication" className="space-y-4 pt-4">
        <div className="rounded-lg border border-border p-4">
          <div className="space-y-1">
            <Label className="text-sm font-medium">Authentication required</Label>
            <p className="text-sm text-muted-foreground">
              All external and management APIs always require a valid API key or an authenticated dashboard session. Unauthenticated requests receive 401.
            </p>
          </div>
        </div>
      </TabsContent>

      <TabsContent value="schedule" className="space-y-4 pt-4">
        <div className="space-y-3">
          <Label
            className={`flex items-center gap-2 cursor-pointer rounded-lg border p-3 ${scheduleMode === 'immediate' ? 'border-primary bg-primary/5' : 'border-border'}`}
          >
            <input
              type="radio"
              name="scheduleMode"
              value="immediate"
              checked={scheduleMode === 'immediate'}
              onChange={() => setScheduleMode('immediate')}
              className="accent-primary"
            />
            <Zap className="h-4 w-4" />
            <span>Immediate</span>
          </Label>
          <Label
            className={`flex items-center gap-2 cursor-pointer rounded-lg border p-3 ${scheduleMode === 'idle' ? 'border-primary bg-primary/5' : 'border-border'}`}
          >
            <input
              type="radio"
              name="scheduleMode"
              value="idle"
              checked={scheduleMode === 'idle'}
              onChange={() => setScheduleMode('idle')}
              className="accent-primary"
            />
            <Clock className="h-4 w-4" />
            <span>When idle (in_flight = 0)</span>
          </Label>
          <Label
            className={`flex items-center gap-2 cursor-pointer rounded-lg border p-3 ${scheduleMode === 'scheduled' ? 'border-primary bg-primary/5' : 'border-border'}`}
          >
            <input
              type="radio"
              name="scheduleMode"
              value="scheduled"
              checked={scheduleMode === 'scheduled'}
              onChange={() => setScheduleMode('scheduled')}
              className="accent-primary"
            />
            <Calendar className="h-4 w-4" />
            <span>Scheduled time</span>
          </Label>
          {scheduleMode === 'scheduled' && (
            <Input
              type="datetime-local"
              value={scheduledAt}
              onChange={(e) => setScheduledAt(e.target.value)}
              className="mt-2"
            />
          )}
        </div>
        <Button
          className="w-full"
          onClick={() => void onSchedule()}
          disabled={isScheduling || isApplyingUpdate || (scheduleMode === 'scheduled' && !scheduledAt)}
        >
          {(isScheduling || isApplyingUpdate) && <Loader2 className="mr-2 h-4 w-4 animate-spin" />}
          {scheduleMode === 'immediate' ? 'Apply now' : 'Schedule'}
        </Button>
      </TabsContent>

      <TabsContent value="history" className="pt-4">
        {isLoadingUpdateHistory ? (
          <p role="status" className="text-sm text-muted-foreground">Loading update history...</p>
        ) : updateHistoryError ? (
          <p role="alert" className="text-sm text-destructive">Failed to load update history: {updateHistoryError}</p>
        ) : updateHistory.length > 0 ? (
          <ol aria-label="Update history" className="max-h-80 space-y-3 overflow-y-auto">
            {updateHistory.map((entry, index) => (
              <li key={`${entry.timestamp}-${entry.kind}-${index}`} className="rounded-lg border border-border p-3">
                <div className="flex items-center justify-between gap-3 text-sm">
                  <span className={entry.kind === 'failed' ? 'font-medium text-destructive' : 'font-medium'}>
                    {entry.kind === 'failed' ? 'Failed' : entry.kind === 'rollback' ? 'Rolled back' : 'Applied'}
                  </span>
                  <span className="font-mono text-muted-foreground">v{entry.version}</span>
                </div>
                <time dateTime={entry.timestamp} className="mt-1 block text-xs text-muted-foreground">
                  {new Date(entry.timestamp).toLocaleString()}
                </time>
                {entry.message && <p className="mt-2 break-words text-sm text-muted-foreground">{entry.message}</p>}
              </li>
            ))}
          </ol>
        ) : (
          <p className="text-sm text-muted-foreground">
            Update history will be available after the first update completes.
          </p>
        )}
      </TabsContent>
    </Tabs>
  )

  const updateBanner = (
    <section className="mb-6">
      <div className="rounded-2xl border border-border/60 bg-card/60 backdrop-blur-xl px-5 py-4 shadow-sm">
        <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
          <div className="flex items-start gap-3">
            <div className="mt-0.5 flex h-9 w-9 items-center justify-center rounded-xl bg-primary/10">
              {applyTimedOut ? (
                <AlertTriangle className="h-5 w-5 text-destructive" />
              ) : applying ? (
                <Loader2 className="h-5 w-5 animate-spin text-primary" />
              ) : (
                <ArrowUpCircle className="h-5 w-5 text-primary" />
              )}
            </div>
            <div className="min-w-0">
              <div className="flex flex-wrap items-center gap-2">
                <p className="font-medium leading-6">{title}</p>
                {updateIsCandidate && <Badge variant="warning">Release candidate</Badge>}
                {payloadHint && (
                  <span className="rounded-full bg-muted px-2 py-0.5 text-xs text-muted-foreground">
                    {payloadHint}
                  </span>
                )}
              </div>
              {description && (
                <p className="mt-0.5 text-sm text-muted-foreground">
                  {description}
                </p>
              )}
              {downloadProgress && (
                <div className="mt-2 w-64">
                  <Progress value={downloadProgressPercent ?? 0} />
                </div>
              )}
              {updateState === 'draining' && drainCountdown != null && (
                <p className="mt-1 text-xs text-muted-foreground">
                  {`Drain timeout in ${drainCountdown}`}
                </p>
              )}
              {updateState === 'applying' && applyTimeoutCountdown != null && (
                <p className="mt-1 text-xs text-muted-foreground">
                  {`Apply timeout in ${applyTimeoutCountdown}`}
                </p>
              )}
              {scheduleInfo && (
                <p className="mt-1 text-xs text-muted-foreground">
                  {scheduleDescription}
                  <button
                    type="button"
                    className="ml-2 text-destructive hover:underline"
                    onClick={() => void onCancelSchedule()}
                  >
                    Cancel
                  </button>
                </p>
              )}
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {link && (
              <a
                href={link}
                target="_blank"
                rel="noreferrer"
                className="inline-flex items-center gap-1 rounded-lg border border-border/60 bg-background/60 px-3 py-2 text-sm hover:bg-background"
              >
                <ExternalLink className="h-4 w-4" />
                Release
              </a>
            )}

            <Button
              variant="outline"
              ref={checkButtonRef}
              onClick={onCheck}
              disabled={!canCheck || isCheckingUpdate || isApplyingUpdate || isApplyingForceUpdate}
              title={
                !isAdmin
                  ? 'Admin role is required'
                  : applying
                    ? 'Update is in progress'
                    : isCooldown
                      ? 'Please wait before checking again'
                      : undefined
              }
            >
              {isCheckingUpdate ? (
                <Loader2 className="h-4 w-4 animate-spin" />
              ) : (
                <RefreshCcw className="h-4 w-4" />
              )}
              Check for updates
            </Button>
            {/* Settings button */}
            {isAdmin && activeTab !== 'settings' && (
              <Dialog open={isSettingsOpen} onOpenChange={setIsSettingsOpen}>
                <DialogTrigger asChild>
                  <Button variant="outline" size="icon" title="Settings">
                    <Settings className="h-4 w-4" />
                  </Button>
                </DialogTrigger>
                <DialogContent className="sm:max-w-lg">
                  <DialogHeader>
                    <DialogTitle>Settings</DialogTitle>
                    <DialogDescription>
                      Configure access control, update scheduling, and history.
                    </DialogDescription>
                  </DialogHeader>
                  {settings}
                </DialogContent>
              </Dialog>
            )}
            {showRestartButton && (
              <Button
                onClick={onApply}
                disabled={!canApply || isApplyingUpdate || isApplyingForceUpdate || applying}
                title={
                  !isAdmin
                    ? 'Admin role is required'
                    : applying
                      ? 'Update is in progress'
                      : undefined
                }
              >
                {isApplyingUpdate || applying ? (
                  <Loader2 className="h-4 w-4 animate-spin" />
                ) : (
                  <ArrowUpCircle className="h-4 w-4" />
                )}
                {restartLabel}
              </Button>
            )}
            <AlertDialog open={isCandidateDialogOpen} onOpenChange={setIsCandidateDialogOpen}>
              <AlertDialogContent onCloseAutoFocus={onCandidateCloseAutoFocus}>
                <AlertDialogHeader>
                  <AlertDialogTitle>
                    {`${approvalIsForSchedule ? 'Schedule' : 'Install'} release candidate v${approvalVersion}?`}
                  </AlertDialogTitle>
                  <AlertDialogDescription>
                    {`Release candidates have not been fully tested. ${ROLLBACK_LIMIT}`}
                  </AlertDialogDescription>
                </AlertDialogHeader>
                <AlertDialogFooter>
                  <AlertDialogCancel disabled={isApplyingUpdate || isScheduling}>Cancel</AlertDialogCancel>
                  <AlertDialogAction
                    disabled={isApplyingUpdate || isScheduling}
                    onClick={(event) => {
                      event.preventDefault()
                      void onApproveCandidate()
                    }}
                  >
                    {(isApplyingUpdate || isScheduling) && <Loader2 className="h-4 w-4 animate-spin" />}
                    {approvalIsForSchedule ? 'Schedule' : 'Restart to update'}
                  </AlertDialogAction>
                </AlertDialogFooter>
              </AlertDialogContent>
            </AlertDialog>
            {showForceButton && (
              <AlertDialog
                open={isForceUpdateDialogOpen}
                onOpenChange={setIsForceUpdateDialogOpen}
              >
                <AlertDialogTrigger asChild>
                  <Button
                    variant="destructive"
                    disabled={!canForceApply || isApplyingUpdate || isApplyingForceUpdate}
                    title={forceUpdateTitle}
                  >
                    {isApplyingForceUpdate ? (
                      <Loader2 className="h-4 w-4 animate-spin" />
                    ) : (
                      <AlertTriangle className="h-4 w-4" />
                    )}
                    Force update now
                  </Button>
                </AlertDialogTrigger>
                <AlertDialogContent>
                  <AlertDialogHeader>
                    <AlertDialogTitle>Force update now?</AlertDialogTitle>
                    <AlertDialogDescription>
                      {approvalIsCandidate && `Release candidate v${approvalVersion} has not been fully tested. `}
                      In-flight inference requests will be terminated immediately and llmlb will restart. Use this only for urgent maintenance.
                      {approvalIsCandidate && ` ${ROLLBACK_LIMIT}`}
                    </AlertDialogDescription>
                  </AlertDialogHeader>
                  <AlertDialogFooter>
                    <AlertDialogCancel disabled={isApplyingForceUpdate}>Cancel</AlertDialogCancel>
                    <AlertDialogAction
                      disabled={isApplyingForceUpdate}
                      onClick={(event) => {
                        event.preventDefault()
                        void onForceApply()
                      }}
                    >
                      {isApplyingForceUpdate ? (
                        <>
                          <Loader2 className="h-4 w-4 animate-spin" />
                          Applying...
                        </>
                      ) : (
                        'Force update'
                      )}
                    </AlertDialogAction>
                  </AlertDialogFooter>
                </AlertDialogContent>
              </AlertDialog>
            )}

            {/* Rollback button */}
            {isAdmin && rollbackAvailable && (
              <AlertDialog
                open={isRollbackDialogOpen}
                onOpenChange={setIsRollbackDialogOpen}
              >
                <AlertDialogTrigger asChild>
                  <Button
                    variant="outline"
                    disabled={!rollbackAvailable || applying}
                    title={
                      !rollbackAvailable
                        ? 'No previous version available'
                        : applying
                          ? 'Update is in progress'
                          : undefined
                    }
                  >
                    <Undo2 className="h-4 w-4" />
                    Rollback to previous version
                  </Button>
                </AlertDialogTrigger>
                <AlertDialogContent>
                  <AlertDialogHeader>
                    <AlertDialogTitle>Rollback to previous version?</AlertDialogTitle>
                    <AlertDialogDescription>
                      This will restore the previous binary and restart llmlb. In-flight requests will complete before the rollback is applied. {ROLLBACK_LIMIT}
                    </AlertDialogDescription>
                  </AlertDialogHeader>
                  <AlertDialogFooter>
                    <AlertDialogCancel disabled={isRollingBack}>Cancel</AlertDialogCancel>
                    <AlertDialogAction
                      disabled={isRollingBack}
                      onClick={(event) => {
                        event.preventDefault()
                        void onRollback()
                      }}
                    >
                      {isRollingBack ? (
                        <>
                          <Loader2 className="h-4 w-4 animate-spin" />
                          Rolling back...
                        </>
                      ) : (
                        'Rollback'
                      )}
                    </AlertDialogAction>
                  </AlertDialogFooter>
                </AlertDialogContent>
              </AlertDialog>
            )}
          </div>
        </div>
      </div>
    </section>
  )

  const overviewError = error && (
    <div className="flex min-h-64 w-full items-center justify-center bg-background">
      <div className="flex flex-col items-center gap-4 text-center">
        <div className="flex h-16 w-16 items-center justify-center rounded-full bg-destructive/10">
          <AlertCircle className="h-8 w-8 text-destructive" />
        </div>
        <div>
          <h2 className="text-lg font-semibold">Failed to load dashboard</h2>
          <p className="mt-1 text-sm text-muted-foreground">
            {lastRefreshed && 'Update delayed · '}{errorMessage}
          </p>
        </div>
        <Button variant="link" onClick={() => refetch()}>
          Try again
        </Button>
      </div>
    </div>
  )

  const throughput = new Map(data?.endpoint_tps?.map(row => [row.endpoint_id, row.aggregate_tps]))
  const ranked = (endpointsData ?? [])
    .filter(endpoint => endpoint.status === 'online' && throughput.get(endpoint.id) != null)
    .map(endpoint => ({ ...endpoint, tps: throughput.get(endpoint.id) ?? 0 }))
    .sort((a, b) => b.tps - a.tps)
  const reports = ['statistics', 'history', 'clients', 'logs']
  const section = reports.includes(activeTab) ? 'overview' : activeTab
  const titles: Record<string, string> = {
    overview: 'Overview', endpoints: 'Endpoints', models: 'Models', users: 'Users',
    orgs: 'Organizations', keys: 'API Keys', audit: 'Audit log', settings: 'Settings',
  }
  const goHome = () => { window.location.hash = 'overview' }

  return (
    <div className="console-layout">
      <Navigation active={section} admin={isAdmin} keys={hasKeys} username={user?.username} version={systemVersion} />
      <div className="min-w-0">
        <Header
          title={titles[section]}
          user={user}
          isConnected={!error}
          lastRefreshed={lastRefreshed}
          fetchTimeMs={fetchTimeMs}
          systemVersion={systemVersion}
          updateState={applyTimedOut ? undefined : update.updateState}
          updateLatest={update.updateLatest}
          minimalViewer={isViewer}
          activityStatus={activityConnectionStatus}
          isActivityStale={activityStatus === 'stale'}
        />
        <main aria-label={titles[section]} className="mx-auto max-w-[1600px] space-y-5 p-4 lg:p-6">
          {error && activeTab !== 'overview' && (
            <div role="status" className="flex flex-wrap items-center gap-3 rounded-lg border p-3 text-sm">
              Overview update delayed
              <Button variant="outline" size="sm" onClick={() => refetch()}>Retry overview</Button>
            </div>
          )}
          {activityStatus === 'stale' && (
            <div role="status" className="flex flex-wrap items-center gap-3 rounded-lg border p-3 text-sm">
              Activity update delayed · Last updated: {activityUpdatedAt ? new Date(activityUpdatedAt).toLocaleTimeString() : '—'}
              <Button variant="outline" size="sm" onClick={() => retryActivity()}>Retry activity</Button>
            </div>
          )}
          {section === 'overview' && isAdmin && (
            <nav aria-label="Reports" className="report-links">
              {Object.entries({ overview: 'Summary', statistics: 'Usage', history: 'Requests', clients: 'Traffic', logs: 'System' })
                .map(([id, label]) => <a key={id} href={'#' + id} aria-current={activeTab === id ? 'page' : undefined}>{label}</a>)}
            </nav>
          )}
          {activeTab === 'overview' && overviewError}
          {activeTab === 'overview' && !error && (
            <>
              <OperationsOverview
                overview={data}
                isLoading={isLoading}
                activity={activityData}
                activityStatus={activityStatus}
                todayRequests={todayRequests}
                showLinks={isAdmin}
              />
              {isAdmin && (
                <section className="rounded-lg border bg-card p-5">
                  <h2 className="text-sm font-semibold">Output speed by endpoint</h2>
                  <p className="mb-4 text-xs text-muted-foreground">Online endpoints with measured token throughput</p>
                  {ranked.length === 0 && <p className="text-sm text-muted-foreground">No measurements available</p>}
                  {ranked.map(endpoint => (
                    <div key={endpoint.id} className="grid grid-cols-[1fr_2fr_auto] items-center gap-3 py-2 text-sm">
                      <span className="truncate">{endpoint.name}</span>
                      <div className="h-2 rounded bg-muted">
                        <div className="h-full rounded bg-primary" style={{ width: (endpoint.tps / (ranked[0].tps || 1)) * 100 + '%' }} />
                      </div>
                      <span className="font-mono">{endpoint.tps.toFixed(1)} tok/s</span>
                    </div>
                  ))}
                  {(endpointsData ?? []).some(endpoint => endpoint.status !== 'online' || throughput.get(endpoint.id) == null) && (
                    <details className="mt-3 border-t pt-3 text-sm">
                      <summary className="cursor-pointer">Excluded from ranking</summary>
                      {endpointsData?.filter(endpoint => endpoint.status !== 'online' || throughput.get(endpoint.id) == null).map(endpoint => (
                        <p key={endpoint.id} className="mt-2 text-muted-foreground">
                          {endpoint.name} · {endpoint.status !== 'online' ? endpoint.status : 'No measured token throughput'}
                        </p>
                      ))}
                    </details>
                  )}
                </section>
              )}
              {isAdmin && updateBanner}
            </>
          )}
          {isAdmin && (activeTab === 'endpoints' || activeTab === 'overview') && (
            <EndpointTable
              endpoints={endpointsData || []}
              isLoading={isLoadingEndpoints}
              activityByEndpoint={activityByEndpoint}
              isActivityStale={activityStatus === 'stale'}
            />
          )}
          {activeTab === 'models' && (
            <ModelsTable viewerMode={isViewer}
              models={viewerModels || []}
              endpoints={endpointsData || []}
              endpointsKnown={endpointsKnown}
              isLoading={isLoadingViewerModels}
              onRefresh={() => { void refetchViewerModels() }}
              view={modelsView}
              onViewChange={setModelsView}
            />
          )}
          {activeTab === 'statistics' && <TokenStatsSection />}
          {activeTab === 'history' && <RequestHistoryTable history={historyItems} isLoading={isLoadingHistory} />}
          {activeTab === 'clients' && <ClientsTab />}
          {activeTab === 'logs' && <LogViewer />}
          {/* Keep pending creations alive across sections, scoped to the signed-in account. */}
          {isAdmin && <UserModal key={'users-' + user?.id} inline open={activeTab === 'users'} onOpenChange={goHome} />}
          {isAdmin && <ApiKeyModal key={'keys-' + user?.id} inline open={activeTab === 'keys'} onOpenChange={goHome} />}
          {user && isViewer && <OrganizationKeys key={'organization-keys-' + user.id} account={user.id} active={activeTab === 'keys'} />}
          {activeTab === 'audit' && <AuditLogPage inline onBack={goHome} />}
          {user && <Organizations key={user.id + ':' + isAdmin} active={activeTab === 'orgs'} account={user.id} admin={isAdmin} />}
          {activeTab === 'settings' && (
            <>
              <section className="flex flex-wrap items-center justify-between gap-3 rounded-lg border bg-card p-5">
                <div><h2 className="font-semibold">Account</h2><p className="text-sm text-muted-foreground">{user?.username}</p></div>
                <Button variant="outline" asChild><a href="/dashboard/change-password.html">Change password</a></Button>
              </section>
              {isAdmin && <NotificationSettings />}
              {isAdmin && <PublicUrlSettings />}
              {isAdmin && updateBanner}
              {isAdmin && <UpdateChannelSettings />}
              {isAdmin && (
                <section className="rounded-lg border bg-card p-5">
                  {settings}
                </section>
              )}
            </>
          )}
        </main>
      </div>
    </div>
  )
}
