import { root, type Role } from '@/lib/api/organizations'
import { type FormEvent } from 'react'
import { useOrganizationsViewModel } from '@/viewmodels/useOrganizationsViewModel'
import { Building2, Mail, Users } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { ApiError } from '@/lib/api/client'
import { type User } from '@/lib/api/users'

const field = 'h-10 w-full rounded-md border bg-background px-3 text-sm'
const panel = 'space-y-4 rounded-lg border bg-card p-5'
const row = 'flex flex-wrap items-end gap-3'
const roleName = (role: Role) => role === 'admin' ? 'Organization administrator' : 'Member'
const value = (data: FormData, key: string) => String(data.get(key) ?? '')

function nameError(text: string) {
  if (/[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\p{Default_Ignorable_Code_Point}]/u.test(text)) return 'Remove control or invisible characters.'
  const length = Array.from(text.trim()).length
  return length < 1 || length > 128 ? 'Enter a name of 1 to 128 characters.' : ''
}

function NameInput({ initial = '', label }: { initial?: string; label: string }) {
  return <label className="min-w-48 flex-1 text-sm">{label}
    <Input name="name" defaultValue={initial} required
      onPaste={event => {
        const text = event.clipboardData.getData('text')
        if (/[\r\n]/.test(text)) {
          event.preventDefault()
          event.currentTarget.setCustomValidity('Remove line breaks before pasting.')
          event.currentTarget.reportValidity()
        }
      }} onChange={event => event.target.setCustomValidity(nameError(event.target.value))} />
  </label>
}

function Accounts({ users }: { users: User[] }) {
  return <label className="min-w-48 flex-1 text-sm">Administrator account
    <select className={field} name="account" required defaultValue="">
      <option value="" disabled>Select account</option>
      {users.filter(u => !u.service && !u.disabled).map(u => <option key={u.id} value={u.id}>{u.username}</option>)}
    </select>
  </label>
}

function RoleSelect({ role = 'member', label }: { role?: Role; label: string }) {
  return <select className={field} aria-label={label} name="role" defaultValue={role}>
    <option value="member">Member</option><option value="admin">Organization administrator</option>
  </select>
}

export function Organizations({ admin, account, active = true }: { admin: boolean; account: string; active?: boolean }) {
  const { archived, showArchived, direct, setDirect, password, setPassword, busy, notice, failure, setFailure, directory, users, options, org, base, manage, roster, switchTo, run } = useOrganizationsViewModel(admin, account, active)
  function submit(action: (data: FormData) => void) {
    return (event: FormEvent<HTMLFormElement>) => {
      event.preventDefault()
      const data = new FormData(event.currentTarget)
      if (data.has('name')) {
        const error = nameError(value(data, 'name'))
        if (error) { setFailure(error); return }
      }
      action(data)
    }
  }
  // Keep the in-flight mutation and unacknowledged password in memory, never in hidden DOM.
  if (!active) return null
  if (!password && directory.isPending) return <p role="status">Loading organizations…</p>
  if (!password && directory.error) return <div role="alert" className={panel}>
    {directory.error instanceof ApiError && directory.error.status === 404 ? 'Organization management is unavailable on this server.' : 'Could not load organizations.'}
    <Button onClick={() => void directory.refetch()}>Retry</Button>
  </div>
  const data = roster.isError ? undefined : roster.data
  return <div className="space-y-5">
    {password && <section className={panel} role="status">
      <h2 className="font-semibold">Initial password · shown once</h2>
      <p>Pass this to the new administrator securely before leaving this page.</p>
      <code className="block break-all rounded bg-muted p-3">{password}</code>
      <Button onClick={() => setPassword('')}>Dismiss password</Button>
    </section>}
    {failure && <p className="text-destructive" role="alert">{failure}</p>}
    {notice && <p role="status">{notice}</p>}
    <fieldset disabled={busy} className="min-w-0 space-y-5">
      {directory.data?.invitations.map(inv => <div key={inv.id} className={panel}>
        <h2 className="flex items-center gap-2"><Mail size={16} /> Invitation to {inv.name}</h2>
        <p>{roleName(inv.role)} · expires {new Date(inv.expires_at * 1000).toLocaleString()}</p>
        <Button onClick={() => void run('/api/me/invitations/' + inv.id + '/accept', 'POST', {}, 'Invitation accepted.')}>Accept invitation</Button>
      </div>)}
      {admin && <details className={panel} open={!directory.data?.all.length}>
        <summary className="cursor-pointer font-semibold">Create organization</summary>
        <form className={row} onSubmit={submit(d => void run(root, 'POST', {
          name: value(d, 'name'), administrators: [direct ? { username: value(d, 'email') } : { user_id: value(d, 'account') }],
        }, 'Organization created.'))}>
          <NameInput label="Organization name" />
          {direct ? <label className="flex-1 text-sm">New administrator email<Input type="email" required name="email" /></label> : <Accounts users={users.data ?? []} />}
          <Button disabled={!!password}>Create organization</Button>
        </form>
        <label className="flex items-center gap-2 text-sm"><input type="checkbox" checked={direct} onChange={e => setDirect(e.target.checked)} /> Create a new administrator account</label>
      </details>}
      {users.isError && <p role="alert">Could not load account choices.</p>}
      <section className={panel}>
        <div className={row}>
          <label className="flex-1 text-sm">Current organization
            <select className={field} value={org?.id ?? ''} disabled={!org} onChange={e => switchTo(e.target.value)}>
              {options.map(o => <option key={o.id} value={o.id}>{o.name}{o.role ? ' · ' + roleName(o.role) : o.state === 'archived' ? ' · Archived' : ''}</option>)}
            </select>
          </label>
          {admin && <label className="flex items-center gap-2 py-2 text-sm"><input type="checkbox" checked={archived} onChange={e => { showArchived(e.target.checked); switchTo('') }} /> Show archived</label>}
        </div>
        {!org && <p>{admin ? 'No active organizations.' : 'No organization memberships. Invitations appear here.'}</p>}
        {org && <div className="flex items-center gap-3"><Building2 size={20} /><h2 className="break-all text-lg font-semibold">{org.name}</h2>
          <span className="text-sm text-muted-foreground">{org.role ? roleName(org.role) : org.state} · Capacity unavailable</span></div>}
      </section>

      {org && admin && org.state === 'archived' && <form className={panel} onSubmit={submit(d => void run(base + '/restore', 'POST', { user_id: value(d, 'account') }, 'Organization restored.'))}>
        <p>Restoring does not reactivate previous memberships or invitations.</p>
        <Accounts users={users.data ?? []} /><Button>Restore organization</Button>
      </form>}
      {org && manage && org.state === 'active' && <div key={org.id} className="space-y-5">
        {admin && <form key={org.name} className={panel + ' ' + row} onSubmit={submit(d => void run(base, 'PUT', { name: value(d, 'name') }, 'Organization renamed.'))}>
          <NameInput label="Organization name" initial={org.name} /><Button>Rename</Button>
        </form>}
        {roster.isPending && <p>Loading members…</p>}
        {roster.isError && <p role="alert">Members unavailable. Check your access and refresh.</p>}
        {data && <>
          <section className={panel}>
            <h2 className="flex items-center gap-2 font-semibold"><Users size={17} /> Members ({data.members.length})</h2>
            {data.members.map(m => <div key={m.user_id + m.role} className={row + ' border-t pt-3'}>
              <span className="min-w-36 flex-1 break-all py-2">{m.username}{m.service && ' (service account)'}{m.disabled && ' (disabled)'}</span>
              <form className="flex gap-2" onSubmit={submit(d => void run(base + '/members/' + m.user_id, 'PUT', { role: value(d, 'role') }, 'Role updated.'))}>
                <RoleSelect role={m.role} label={'Role for ' + m.username} /><Button variant="outline">Save</Button>
              </form>
              <Button variant="outline" onClick={() => {
                if (window.confirm('Remove ' + m.username + ' from ' + org.name + '?')) void run(base + '/members/' + m.user_id, 'DELETE', {}, 'Membership removed.')
              }}>Remove</Button>
            </div>)}
          </section>
          <section className={panel}>
            <h2 className="font-semibold">Pending invitations ({data.invitations.length}/20)</h2>
            <form className={row} onSubmit={submit(d => void run(base + '/invitations', 'POST', { email: value(d, 'email'), role: value(d, 'role') }, 'Invitation created. Delivery is not confirmed.'))}>
              <label className="flex-1 text-sm">Invite by email<Input required type="email" name="email" /></label>
              <div><RoleSelect label="Invitation role" /></div>
              <Button disabled={data.invitations.length >= 20}>Invite</Button>
            </form>
            {data.invitations.map(i => <div className={row} key={i.id}>
              <span className="flex-1 break-all">{i.email} · {roleName(i.role)} · expires {new Date(i.expires_at * 1000).toLocaleDateString()}</span>
              <Button variant="outline" onClick={() => void run(base + '/invitations/' + i.id, 'DELETE', {}, 'Invitation cancelled.')}>Cancel invitation</Button>
            </div>)}
          </section>
          {admin && <details className={panel}>
            <summary className="cursor-pointer font-semibold text-destructive">Archive organization</summary>
            <p>Ends {data.members.length} memberships, leaving {data.losing_last_membership} without an organization. Cancels {data.invitations.length} invitations. Revokes {data.active_api_keys} active API keys. Usage history and audit records remain.</p>
            <form className={row} onSubmit={submit(d => void run(base + '/archive', 'POST', { name: value(d, 'name') }, 'Organization archived.'))}>
              <NameInput label={'Enter ' + org.name + ' to confirm'} />
              <Button variant="destructive">Archive</Button>
            </form>
          </details>}
        </>}
      </div>}
    </fieldset>
  </div>
}
