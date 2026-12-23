import { useCallback, useState } from 'react'
import { useQuery, type UseQueryResult } from '@tanstack/react-query'
import { dashboardApi } from '@/lib/api/dashboard'
import { systemApi } from '@/lib/api/system'
import type { DashboardActivity, DashboardOverview, RequestResponsesPage } from '@/lib/api/dashboard'
import type { DashboardEndpoint } from '@/lib/api/endpoints'
import type { SystemInfo } from '@/lib/api/system'
import { queryKeys } from '@/lib/queryKeys'
import { useInvalidateOn } from '@/hooks/useInvalidateOn'

export interface DashboardDataViewModel extends Pick<UseQueryResult<DashboardOverview>,
  'data' | 'isLoading' | 'error' | 'refetch'
> {
  systemInfo: SystemInfo | undefined
  requestResponsesData: RequestResponsesPage | undefined
  isLoadingHistory: boolean
  endpointsData: DashboardEndpoint[] | undefined
  isLoadingEndpoints: boolean
  endpointsKnown: boolean
  retryActivity: () => void
  activityUpdatedAt: number
  lastRefreshed: Date | null
  fetchTimeMs: number | null
  activityData: DashboardActivity | undefined
  activityError: Error | null
  todayRequests: number | undefined
}

/** The notified queries composed by the dashboard page ViewModel. */
export function useDashboardDataViewModel({ pollingInterval, isViewer }: {
  pollingInterval: number
  isViewer: boolean
}): DashboardDataViewModel {
  const [fetchTimeMs, setFetchTimeMs] = useState<number | null>(null)
  const fetchWithTiming = useCallback(async () => {
    const started = performance.now()
    const result = await dashboardApi.getOverview()
    setFetchTimeMs(Math.round(performance.now() - started))
    return result
  }, [])

  const { data, isLoading, error, refetch, dataUpdatedAt } = useQuery({
    queryKey: queryKeys.dashboardOverview(),
    queryFn: fetchWithTiming,
    refetchInterval: pollingInterval,
  })
  useInvalidateOn(['endpoints', 'metrics'], queryKeys.dashboardOverview())

  // The lightweight ring must advance during idle periods and without a socket.
  // Viewers share the overview's read access; management queries stay restricted.
  const { data: activityData, error: activityError, refetch: retryActivity, dataUpdatedAt: activityUpdatedAt } = useQuery({
    queryKey: queryKeys.dashboardActivity(),
    queryFn: () => dashboardApi.getActivity(),
    refetchInterval: 1000,
    retry: false,
  })
  useInvalidateOn(['metrics'], queryKeys.dashboardActivity())

  const { data: dailyStats } = useQuery({
    queryKey: queryKeys.dashboardTodayRequests(),
    enabled: !isViewer,
    queryFn: () => dashboardApi.getDailyTokenStats(1),
    refetchInterval: 5000,
  })
  useInvalidateOn(['metrics'], queryKeys.dashboardTodayRequests())
  // Daily statistics use UTC dates. A missing day is an actual zero; loading is unknown.
  const today = new Date().toISOString().slice(0, 10)
  const todayRequests = !isViewer && dailyStats ? dailyStats.find((day) => day.date === today)?.request_count ?? 0 : undefined

  const { data: systemInfo } = useQuery({
    queryKey: queryKeys.systemInfo(),
    queryFn: () => systemApi.getSystem(),
    refetchInterval: pollingInterval,
    enabled: !isViewer,
  })
  useInvalidateOn(['system'], queryKeys.systemInfo())

  const { data: requestResponsesData, isLoading: isLoadingHistory } = useQuery({
    queryKey: queryKeys.requestResponses(),
    queryFn: () => dashboardApi.getRequestResponses({ limit: 100 }),
    refetchInterval: pollingInterval,
    enabled: !isViewer,
  })
  useInvalidateOn(['endpoints'], queryKeys.requestResponses())

  const { data: endpointsData, isLoading: isLoadingEndpoints, isSuccess: endpointsKnown } = useQuery({
    queryKey: queryKeys.dashboardEndpoints(),
    queryFn: () => dashboardApi.getEndpoints(),
    refetchInterval: pollingInterval,
    enabled: !isViewer,
  })
  useInvalidateOn(['endpoints'], queryKeys.dashboardEndpoints())

  return {
    data, isLoading, error, refetch, systemInfo, requestResponsesData,
    isLoadingHistory, endpointsData, isLoadingEndpoints, fetchTimeMs,
    lastRefreshed: dataUpdatedAt ? new Date(dataUpdatedAt) : null,
    activityData, activityError, todayRequests, endpointsKnown, retryActivity, activityUpdatedAt,
  }
}
