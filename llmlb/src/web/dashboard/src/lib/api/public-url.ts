// Public URL used in mailed links (Issue #1047)

import { fetchWithAuth } from './client'
import type { NotificationStatus } from './notifications'

export interface PublicUrlResponse {
  /** `null` when not set. */
  public_url: string | null
  /** Whether password reset links can be mailed, and why not. */
  password_reset: NotificationStatus
  /** `YYYY-MM-DD HH:MM reason`, or `null` when the last delivery succeeded. */
  last_error: string | null
}

export const publicUrlApi = {
  get: () => fetchWithAuth<PublicUrlResponse>('/api/dashboard/public-url'),

  /** `null` clears the URL. */
  update: (publicUrl: string | null) =>
    fetchWithAuth<PublicUrlResponse>('/api/dashboard/public-url', {
      method: 'PUT',
      body: JSON.stringify({ public_url: publicUrl }),
    }),
}
