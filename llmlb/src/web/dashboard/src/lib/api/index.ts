// API module re-exports
// All imports from '@/lib/api' continue to work via this barrel file

export { ApiError, fetchWithAuth, getCsrfToken, API_BASE } from './client'

export { authApi } from './auth'
export type { RegisterRequest, RegisterResponse } from './auth'

export { dashboardApi } from './dashboard'
export type {
  DashboardOperations,
  DashboardCapacity,
  DashboardActionItem,
  RequestHistoryItem,
  RequestResponseRecord,
  RequestResponsesPage,
  EndpointTpsSummary,
  TpsApiKind,
  TpsSource,
  DashboardOverview,
  DashboardActivity,
  RequestActivity,
  EndpointRequestActivity,
  LogEntry,
  LogResponse,
  TokenStats,
  DailyTokenStats,
  MonthlyTokenStats,
} from './dashboard'

export {
  endpointsApi,
  CREATE_ENDPOINT_TIMEOUT_GUIDANCE,
  getRecommendedInferenceTimeout,
  getRecommendedInferenceTimeoutLabel,
} from './endpoints'
export type {
  EndpointType,
  DashboardEndpoint,
  DownloadTask,
  EndpointTodayStats,
  EndpointDailyStatEntry,
  ModelStatEntry,
  ModelTpsEntry,
} from './endpoints'

export { modelsApi } from './models'
export type {
  LifecycleStatus,
  DownloadProgress,
  ModelCapabilities,
  OpenAIModel,
  OpenAIModelsResponse,
  RegisteredModelView,
  ModelsView,
} from './models'

export { chatApi } from './chat'
export type {
  ChatMessage,
  ChatCompletionRequest,
  ImageGenerationRequest,
  GeneratedImage,
  ImageGenerationResponse,
} from './chat'

export { systemApi } from './system'
export type {
  UpdatePayloadState,
  UpdateState,
  SystemInfo,
  ScheduleInfo,
  ApplyUpdateResponse,
  ForceApplyUpdateResponse,
  CreateScheduleRequest,
  RollbackResponse,
  VersionResponse,
} from './system'

export { apiKeysApi } from './api-keys'
export type {
  ApiKeyKind,
  ApiKeyPermission,
  ApiKeyState,
  ApiKey,
  CreateApiKeyRequest,
  CreateApiKeyResponse,
} from './api-keys'

export { registrationRequestsApi } from './registration-requests'
export type { RegistrationRequest } from './registration-requests'

export { usersApi } from './users'
export type { User, CreateUserResponse } from './users'

export { notificationsApi } from './notifications'
export type {
  NotificationLanguage,
  NotificationState,
  NotificationSettings,
  NotificationStatus,
  NotificationRecipient,
  NotificationSettingsResponse,
} from './notifications'

export { publicUrlApi, type PublicUrlResponse } from './public-url'

export { auditLogApi } from './audit-log'
export type {
  AuditLogEntry,
  AuditLogListResponse,
  HashChainVerifyResult,
  AuditLogFilters,
} from './audit-log'

export { catalogApi } from './catalog'
export type {
  CatalogSearchResult,
  CatalogSearchResponse,
  CatalogModelDetail,
  RecommendedEndpoint,
} from './catalog'

export { clientsApi } from './clients'
export type {
  ClientIpRanking,
  ClientRankingResponse,
  UniqueIpTimelinePoint,
  ModelDistribution,
  HeatmapCell,
  ClientDetailResponse,
  ClientRecentRequest,
  HourlyPattern,
  ClientApiKeyUsage,
} from './clients'
