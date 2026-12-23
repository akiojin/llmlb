import { fetchWithAuth } from './client'

export type Role = 'admin' | 'member'
export type Org = { id: string; name: string; state: 'active' | 'archived'; role?: Role }
export type Invite = { id: string; role: Role; expires_at: number }
export type Personal = { memberships: Org[]; invitations: (Invite & { name: string })[] }
export type Roster = {
  members: { user_id: string; username: string; role: Role; service: boolean; disabled: boolean }[]
  invitations: (Invite & { email: string })[]
  losing_last_membership?: number
  active_api_keys?: number
}
export const root = '/api/organizations'

export const organizationsApi = {
  mine: (signal?: AbortSignal) => fetchWithAuth<Personal>('/api/me/organizations', { signal }),
  list: (signal?: AbortSignal) => fetchWithAuth<{ organizations: Org[] }>(root, { signal }),
  members: (id: string, signal?: AbortSignal) => fetchWithAuth<Roster>(root + '/' + id + '/members', { signal }),
  update: (path: string, method: string, body: unknown) =>
    fetchWithAuth<{ organization?: Org; initial_passwords?: { generated_password: string }[] }>(
      path, { method, body: JSON.stringify(body) },
    ),
}
