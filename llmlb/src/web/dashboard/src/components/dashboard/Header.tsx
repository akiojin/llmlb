import { useState } from 'react'
import { useAuth } from '@/hooks/useAuth'
import { useTheme } from '@/hooks/useTheme'
import { Button } from '@/components/ui/button'
import {
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuItem,
  DropdownMenuLabel,
  DropdownMenuSeparator,
  DropdownMenuTrigger,
} from '@/components/ui/dropdown-menu'
import { ActivityConnectionStatus } from './ActivityConnectionStatus'
import {
  KeyRound,
  LogOut,
  Moon,
  Network,
  Sun,
  User,
  RefreshCw,
} from 'lucide-react'

type UpdateStateSummary =
  | 'up_to_date'
  | 'available'
  | 'draining'
  | 'applying'
  | 'failed'
  | undefined

interface HeaderProps {
  title?: string
  user: { username: string; role: string } | null
  isConnected?: boolean
  lastRefreshed?: Date | null
  fetchTimeMs?: number | null
  systemVersion?: string | null
  updateState?: UpdateStateSummary
  updateLatest?: string | null
  minimalViewer?: boolean
  activityStatus?: 'live' | 'polling'
  isActivityStale?: boolean
}

export function Header({
  title = 'Overview',
  user,
  isConnected = true,
  lastRefreshed,
  fetchTimeMs,
  systemVersion,
  updateState,
  updateLatest,
  minimalViewer = false,
  activityStatus,
  isActivityStale,
}: HeaderProps) {
  const { logout } = useAuth()
  const { theme, toggleTheme } = useTheme()
  const [isRefreshing, setIsRefreshing] = useState(false)
  const displayVersion = systemVersion ?? '--'

  const handleRefresh = () => {
    setIsRefreshing(true)
    window.location.reload()
  }

  return (
    <>
      <header className="sticky top-0 z-40 border-b border-border/50 bg-background/80 backdrop-blur-xl">
        <div className="mx-auto flex min-h-16 max-w-[1600px] flex-wrap items-center justify-between gap-y-2 px-4 py-2 sm:px-6 lg:px-8">
          <div className="flex items-center gap-3">
            <h1 className="text-lg font-semibold tracking-tight">{title}</h1>
            <span id="current-version" className="sr-only">Current v{displayVersion}</span>
            {!minimalViewer && (
              <p className="flex items-center gap-1.5 text-xs">
                {updateState && updateState !== 'up_to_date' && (
                  <>
                    <span
                      aria-hidden="true"
                      className={`h-2 w-2 rounded-full ${updateState === 'failed' ? 'bg-red-500' : 'bg-yellow-500'}`}
                    />
                    {updateState === 'failed' && <a href="#settings" className="text-destructive">Update failed</a>}
                    {(updateState === 'applying' || updateState === 'draining') && <span>Updating...</span>}
                    {updateState === 'available' && (
                      <a className="text-accent-foreground" href="#settings">
                        {updateLatest ? `v${updateLatest} available` : 'Update available'}
                      </a>
                    )}
                  </>
                )}
                {updateState === 'up_to_date' && (
                  <span className="h-2 w-2 rounded-full bg-green-500" role="img" aria-label="Up to date" title="Up to date" />
                )}
              </p>
            )}
          </div>

          {/* Status Indicators */}
          <div className="flex flex-col items-start gap-0.5 text-[11px] text-muted-foreground">
            {!minimalViewer && (
              <span id="connection-status" className="flex items-center gap-1.5">
                <span className={`h-2 w-2 rounded-full ${isConnected ? 'bg-green-500' : 'bg-red-500'}`} />
                {`Connection: ${isConnected ? 'Online' : 'Offline'}`}
              </span>
            )}
            <span id="last-refreshed">Last updated: {lastRefreshed?.toLocaleTimeString() ?? '--:--:--'}</span>
            {!minimalViewer && <span id="refresh-metrics">Fetch time: {fetchTimeMs ?? '--'}ms</span>}
          </div>

          {/* Actions */}
          <div className="flex flex-wrap items-center justify-end gap-2">
            {activityStatus ? <ActivityConnectionStatus status={activityStatus} isStale={isActivityStale} /> : null}
            <Button
              id="lb-playground-button"
              variant="outline"
              size="sm"
              className="hidden lg:inline-flex"
              onClick={() => {
                window.location.hash = 'lb-playground'
              }}
            >
              <Network className="mr-2 h-4 w-4" />
              LB Playground
            </Button>

            {/* Refresh Button */}
            <Button
              id="refresh-button"
              variant="outline"
              size="icon"
              onClick={handleRefresh}
              disabled={isRefreshing}
              aria-label="Refresh dashboard"
              title="Refresh"
            >
              <RefreshCw
                className={`h-4 w-4 ${isRefreshing ? 'animate-spin' : ''}`}
              />
            </Button>

            {/* Theme Toggle */}
            <Button
              id="theme-toggle"
              variant="outline"
              size="icon"
              onClick={toggleTheme}
              aria-label={theme === 'dark' ? 'Switch to light mode' : 'Switch to dark mode'}
              title="Toggle theme"
            >
              {theme === 'dark' ? (
                <Sun className="h-4 w-4" />
              ) : (
                <Moon className="h-4 w-4" />
              )}
            </Button>

            {/* User Menu */}
            <DropdownMenu>
              <DropdownMenuTrigger asChild>
                <Button variant="outline" size="icon" className="relative" aria-label="User menu">
                  <User className="h-4 w-4" />
                </Button>
              </DropdownMenuTrigger>
              <DropdownMenuContent align="end" className="w-56">
                <DropdownMenuLabel>
                  <div className="flex flex-col space-y-1">
                    <p className="text-sm font-medium">{user?.username}</p>
                    <p className="text-xs text-muted-foreground capitalize">
                      {user?.role}
                    </p>
                  </div>
                </DropdownMenuLabel>
                <DropdownMenuSeparator />

                {/* Mobile-only items */}
                <DropdownMenuItem
                  onClick={() => {
                    window.location.hash = 'lb-playground'
                  }}
                  className="lg:hidden"
                >
                  <Network className="mr-2 h-4 w-4" />
                  LB Playground
                </DropdownMenuItem>
                <DropdownMenuSeparator className="sm:hidden" />

                <DropdownMenuItem
                  onClick={() => {
                    window.location.href = '/dashboard/change-password.html'
                  }}
                >
                  <KeyRound className="mr-2 h-4 w-4" />
                  Change Password
                </DropdownMenuItem>
                <DropdownMenuItem onClick={logout} className="text-destructive">
                  <LogOut className="mr-2 h-4 w-4" />
                  Sign out
                </DropdownMenuItem>
              </DropdownMenuContent>
            </DropdownMenu>
          </div>
        </div>
      </header>

    </>
  )
}
