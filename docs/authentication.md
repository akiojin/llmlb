# Authentication

llmlb always requires authentication. There is no anonymous / no-auth mode: protected APIs reject
unauthenticated requests with `401 Unauthorized`. On first boot llmlb provisions an admin account
(from `ADMIN_PASSWORD` or an interactive prompt; debug builds also accept `admin` / `test`).

llmlb uses two authentication mechanisms:

1. **JWT** for the dashboard and management APIs (`/api/*`).
   - `/api/dashboard/*` is **JWT-only** (API keys are rejected).
2. **API keys** for the OpenAI-compatible API (`/v1/*`) and selected `/api/*` endpoints for
   ops automation.

The canonical API list lives in `README.md` / `README.ja.md`.
Requirements live in the [authentication spec](../specs/auth/api-authentication.json); remaining
tasks are tracked in GitHub Issues. The original discussion is kept in
[Issue #580](https://github.com/akiojin/llmlb/issues/580).

## JWT (dashboard + management)

- `POST /api/auth/login`
- `POST /api/auth/logout`
- `GET /api/auth/me`
- `PUT /api/auth/change-password` (requires `current_password`)

### Password reset

- `POST /api/auth/forgot-password` (no auth) records a reset request for an email ID. It always
  returns `202`, so account existence is not revealed.
- When operational notifications, SMTP and the public URL are all set, a reset link is mailed to the
  sign-in address (never to the separate notification email). The link always starts with the
  configured public URL; request headers are not used. It is valid for 30 minutes and works once.
  One account receives at most one mail every 5 minutes and 5 mails in 24 hours; further requests get
  the same answer and leave the last link valid.
- An administrator sets the public URL in Dashboard > Settings or with
  `PUT /api/dashboard/public-url` (`https` only, except `http` on localhost). Changes are audited. The
  same screen shows why links cannot be mailed and the last delivery failure.
- Accounts whose sign-in name is not an email address, and servers without mail, use the next step.
- An administrator sets the new password in Dashboard > Users (edit the user) and hands it to the
  user. The user should change it after signing in.
- `POST /api/auth/reset-password` (no auth) consumes a reset token and sets `new_password`. Tokens
  expire, are single-use, and only the latest token per user is valid.
- Only the SHA-256 hash of a token is stored. A successful reset or password change bumps
  `password_changed_at`, which revokes existing sessions.

Accepted transports:

- `Authorization: Bearer <jwt>`
- HttpOnly cookie `llmlb_jwt` (used by the dashboard)

### CSRF (cookie auth only)

When authenticating via cookies and making mutating requests (POST/PUT/PATCH/DELETE):

- send `X-CSRF-Token: <token>` where `<token>` is the value of the `llmlb_csrf` cookie
- `Origin`/`Referer` must match the dashboard origin

If you authenticate via `Authorization` header, CSRF checks are not applied.

## API keys

Clients send the key via:

- `Authorization: Bearer <api_key>`
- `X-API-Key: <api_key>`

### Permissions

API keys carry a list of `permissions` (string IDs). The backend default-denies: keys without
permissions cannot access protected endpoints.

| Permission | Grants |
|---|---|
| `openai.inference` | OpenAI-compatible inference endpoints (`POST /v1/*` except `GET /v1/models*`) |
| `openai.models.read` | Model discovery (`GET /v1/models`, `GET /v1/models/:model_id`) |
| `endpoints.read` | Read-only endpoint APIs (`GET /api/endpoints*`) |
| `endpoints.manage` | Endpoint mutations (`POST/PUT/DELETE /api/endpoints*`, `POST /api/endpoints/:id/test`, `POST /api/endpoints/:id/sync`, `POST /api/endpoints/:id/download`) |
| `users.manage` | User management and listing pending registrations (`/api/users*`, `GET /api/registration-requests`) |
| `models.manage` | Model register/delete (`POST /api/models/register`, `DELETE /api/models/*`) |
| `registry.read` | Model registry access (`GET /api/models/registry/*`) and model list endpoints (`GET /api/models`, `GET /api/models/hub`) |
| `logs.read` | Node log proxy (`GET /api/nodes/:node_id/logs`) |
| `metrics.read` | Metrics export (`GET /api/metrics/cloud`, `GET /api/metrics/cloud/export`) |

### Attribution and management

Every new key belongs to one account and one organization, and carries an expiry. Only global
administrators issue, change and revoke keys (JWT-only):

- `GET /api/me/api-keys`: every key, with user, organization, issuer and state
- `POST /api/me/api-keys`: `name`, `kind`, `user_id`, `organization_id`, `permissions` and
  `expires_in_days` (1 to 365) are all required. The full key is returned only here.
- `PUT /api/me/api-keys/:id`: change the name or the expiry
- `DELETE /api/me/api-keys/:id`: revoke. The record stays in the list.
- `POST /api/service-accounts`: create an account without sign-in for services (`name`,
  `organization_ids`)
- `POST /api/users/:id/disable`: disable an account. Its keys and sessions stop.

The user and the organization of a key cannot be changed after issue. Requests made with the key
are recorded under both.

| Kind | Stops working when |
|---|---|
| `personal` | its user or its issuer is disabled or deleted, or its user leaves the organization |
| `shared` | its user is disabled or deleted, or leaves the organization. It outlives its issuer |

Permissions beyond `openai.*` work only while the issuer is still a global administrator.

Archiving an organization revokes all of its keys. Organization administrators can list the keys of
their own organization and stop active shared keys:

- `GET /api/organizations/:id/api-keys`: the issuer is shown as a role, not by name
- `POST /api/organizations/:id/api-keys/:key_id/stop`

A stopped, expired or unavailable key gets `401` from the next request on. If the state of a key
cannot be read, the request is refused with `503`.

Keys issued before attribution was introduced keep working for their creator and are shown as
unattributed. Issue a new key to attribute their use to an organization.

Note: For routes that accept either JWT or API key, llmlb prefers JWT if present. Avoid sending a
JWT-looking token (three dot-separated segments) as an API key in `Authorization: Bearer`.

### Debug keys (debug builds only)

In debug builds (`#[cfg(debug_assertions)]`) the following API keys are accepted:

- `sk_debug`: all permissions
- `sk_debug_admin`: all permissions
- `sk_debug_api`: `openai.inference` + `openai.models.read`
- `sk_debug_runtime`: `registry.read`

## Registration approval

Public registration (`POST /api/auth/register`) accepts an email-format `username` and
`password`, returning `202` with `status: "pending"`. Passwords are hashed in a separate
request table; no user or authentication token exists before approval. Pending and
rejected applicants receive the same login error as nonexistent users.

Administrators review pending requests in Manage Users or use
`GET /api/registration-requests`. A key with `users.manage` can list requests.
Approval and rejection require a global administrator's JWT.

1. Create or restore an active organization in Organizations if necessary.
2. In Manage Users, select the system role (`viewer` by default or `admin`), one active
   organization and the organization role (`member` or `admin`).
3. Submit `POST /api/registration-requests/:id/approve` with `role`, `organization_id`
   and `organization_role`. Missing assignment or an archived organization returns
   HTTP 400. The request remains pending. Refresh the choices and retry.
4. To reject instead, use `DELETE /api/registration-requests/:id`. Reapplication is allowed.

Pending requests are limited to 100, and usernames are unique across users and requests.
New requests use the existing administrator notification settings and email addresses.
Missing mail configuration or a delivery failure does not reject a registration.
Organization invitations are separate from the registration codes retired in 6.4.0.
A new recipient sets a password and accepts the invitation directly. This creates a
regular viewer with the invited membership and withdraws any pending request for the
same address. Existing users sign in to accept. Instance-wide request history, detail,
export and client reports require a global administrator, even for organization admins.

### Inference and membership

For ordinary accounts, each Playground request (including direct endpoint chat and
image generation) and each OpenAI or Anthropic inference request requires at least
one active organization membership. An invitation alone does not count. The server
checks current membership even for an existing session or a previously issued key.
Removing the last active membership blocks the next request. A database lookup
failure does not grant access. Global administrators do not need a membership.

This check uses the account that created a self-issued key. It does not bind the key
to a specific organization. If a second active membership remains, the account
can still use shared inference.

### Removing a user

The global administrator coordinating removal should pause new invitations to the user,
assign successors for any last administrator roles, and remove each membership in
Organizations using an administrator session. Then delete the user in Manage Users or
via `DELETE /api/users/:id`. A `users.manage` key cannot remove organization memberships.
HTTP 409 means the account still exists and access has not been revoked. Recheck for
new memberships and repeat removal. Verify the successful deletion (204), absence
from the user list and rejection of the old session before marking removal complete.
Changing the login username cancels all outstanding invitations to the previous
address across organizations. Deletion cancels invitations to the current login
address. Each operation commits the cancellations and their audit events together
with the account change. A failed change leaves the invitations intact. Updating
only the notification address does not cancel invitations. Invitations issued
after the change are separate and must be managed independently.

### Organization schema upgrade

SQLx applies migrations at startup. Once migration `20261222000001` is recorded, even
an empty organization directory prevents the previous binary from opening that DB.
Do not remove migration records or bypass version checks.

1. Before switching, stop intake, drain outstanding requests and stop all writers.
   Preserve a consistent pre-upgrade SQLite backup including committed WAL data and
   the associated audit stores. Record the binary version, migration versions and counts.
   Rehearse startup on an isolated copy without outbound delivery. Keep the original
   untouched. Verify the old binary starts on a separate restored copy.
2. With migration approval, start the new binary on a separate working copy. Keep
   general traffic closed. Allow only controlled setup and verification access.
   The migration creates no memberships for existing users. Even a valid key or
   session will receive HTTP 403 for inference if its non-admin account has no
   active membership. A successful health check alone is insufficient.
3. Identify the existing users who must retain inference access, including owners
   of keys used by clients. Match each login to its intended organization and role.
   In **Organizations**, a global administrator creates each required organization
   with an initial administrator, or selects an existing active organization.
   Invite each remaining user at their current email-format login address. Resolve
   any login that cannot receive an invitation before proceeding.
4. Each existing recipient signs in with their existing account, opens
   **Organizations** and accepts the invitation. They can do this even when email
   delivery is disabled. Verify the organization and role in the user's memberships
   and the administrator's member list. A pending invitation does not grant access.
5. Before reopening, have each affected user verify Playground inference using their
   actual session and run a controlled request with each client's existing key on
   its normal OpenAI or Anthropic route. Use a known working model and non-sensitive
   input. Confirm successful inference, and confirm an unassigned non-admin account
   still receives 403. Record results without credentials or invitation codes.
   Verify accounts, request attribution and audit continuity. Keep intake closed
   if any required client fails or an intended assignment is missing.
6. If checks fail **before intake resumes**, stop the new process, isolate its DB and
   restart the old binary with the preserved pre-upgrade DB or a verified restore.
   Confirm the original versions and counts before reopening. The old DB does not
   contain setup changes on the working copy. Repeat assignment and verification
   on the next attempt.
7. **After intake resumes**, a snapshot restore loses subsequent changes. Stop intake,
   preserve both databases and repair the new version. Reconcile accounts, memberships,
   invitations, usage and audit events without replaying requests. Reopen only the
   repaired new version after reconciliation. Keep the old DB and test copies isolated
   until evidence is preserved and each deletion is separately authorized.
