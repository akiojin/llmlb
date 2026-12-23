// API Keys API

import { fetchWithAuth } from './client'

export type ApiKeyPermission =
  | 'openai.inference'
  | 'openai.models.read'
  | 'endpoints.read'
  | 'endpoints.manage'
  | 'api_keys.manage'
  | 'users.manage'
  | 'models.manage'
  | 'registry.read'
  | 'logs.read'
  | 'metrics.read'

export type ApiKeyKind = 'personal' | 'shared'

/** Whether the next request with the key is accepted, and if not, why. */
export type ApiKeyState = 'active' | 'expired' | 'revoked' | 'unavailable'

export interface ApiKey {
  id: string
  name: string
  key_prefix: string | null
  /** `null` for keys issued before keys belonged to an organization. */
  kind: ApiKeyKind | null
  user: { id: string; name: string | null; service: boolean | null } | null
  created_at: string
  expires_at: string | null
  last_used_at: string | null
  state: ApiKeyState
  permissions: ApiKeyPermission[]
  /** Only in answers to a global administrator. */
  issuer?: { id: string; name: string | null }
  organization?: { id: string; name: string | null } | null
}

export interface CreateApiKeyRequest {
  name: string
  kind: ApiKeyKind
  user_id: string
  organization_id: string
  permissions: ApiKeyPermission[]
  expires_in_days: number
}

/** The full key is only returned here. */
export type CreateApiKeyResponse = ApiKey & { key: string }

const organizationKeys = (organization: string) =>
  `/api/organizations/${encodeURIComponent(organization)}/api-keys`

export const apiKeysApi = {
  list: () =>
    fetchWithAuth<{ api_keys: ApiKey[] }>('/api/me/api-keys').then(
      (res) => res.api_keys
    ),

  create: (data: CreateApiKeyRequest) =>
    fetchWithAuth<CreateApiKeyResponse>('/api/me/api-keys', {
      method: 'POST',
      body: JSON.stringify(data),
    }),

  revoke: (id: string) =>
    fetchWithAuth<void>(`/api/me/api-keys/${id}`, { method: 'DELETE' }),

  /** Keys of one organization, as its administrator sees them. */
  listOrganization: (organization: string, signal?: AbortSignal) =>
    fetchWithAuth<{ api_keys: ApiKey[] }>(organizationKeys(organization), { signal }).then(
      (res) => res.api_keys
    ),

  stop: (organization: string, id: string) =>
    fetchWithAuth<void>(`${organizationKeys(organization)}/${id}/stop`, { method: 'POST' }),
}
