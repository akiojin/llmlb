import type { ApiKey } from '@/lib/api'
import { formatRelativeTime } from '@/lib/utils'

export interface ApiKeyRow extends ApiKey {
  kindLabel: string
  userLabel: string
  organizationLabel: string
  issuerLabel: string
  createdLabel: string
  expiresLabel: string
  /** The exact moment of expiry. */
  expiresTitle?: string
  lastUsedLabel: string
  stateLabel: string
}

const kinds = { personal: 'Personal', shared: 'Shared' }
const states = { active: 'Active', expired: 'Expired', revoked: 'Revoked', unavailable: 'Unavailable' }

/** What a key table shows. An organization's own list names the issuer by role only. */
export function toApiKeyRow(key: ApiKey): ApiKeyRow {
  const deleted = 'Deleted account'
  return {
    ...key,
    kindLabel: key.kind ? kinds[key.kind] : '—',
    userLabel: key.user
      ? (key.user.name ?? deleted) + (key.user.service ? ' (service account)' : '')
      : '—',
    organizationLabel: key.organization?.name ?? '—',
    issuerLabel: key.issuer ? key.issuer.name ?? deleted : 'Global administrator',
    createdLabel: new Date(key.created_at).toLocaleDateString(),
    expiresLabel: key.expires_at ? new Date(key.expires_at).toLocaleDateString() : 'No expiry',
    expiresTitle: key.expires_at ? new Date(key.expires_at).toLocaleString() : undefined,
    lastUsedLabel: key.last_used_at ? formatRelativeTime(key.last_used_at) : 'Never',
    stateLabel: !key.kind && key.state === 'active' ? 'Unattributed' : states[key.state],
  }
}
