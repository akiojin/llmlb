import { Activity, Boxes, Building2, Cpu, KeyRound, Menu, Server, Settings, ShieldCheck, Users, X } from 'lucide-react'
import { Badge } from '@/components/ui/badge'
import { usePendingRegistrationCountViewModel } from '@/viewmodels/useRegistrationRequestsViewModel'
import { useState } from 'react'

const groups = [
  { title: 'Operations', items: [
    { id: 'overview', label: 'Overview', icon: Activity },
    { id: 'endpoints', label: 'Endpoints', icon: Server },
    { id: 'models', label: 'Models', icon: Boxes },
  ] },
  { title: 'Tenants', items: [
    { id: 'orgs', label: 'Organizations', icon: Building2 },
    { id: 'users', label: 'Users', icon: Users },
    { id: 'keys', label: 'API Keys', icon: KeyRound },
  ] },
  { title: 'Administration', items: [
    { id: 'audit', label: 'Audit log', icon: ShieldCheck },
    { id: 'settings', label: 'Settings', icon: Settings },
  ] },
]

interface NavigationProps {
  active: string
  admin: boolean
  keys: boolean
  username?: string
  version: string | null
}

export function Navigation({ active, admin, keys, username, version }: NavigationProps) {
  const { pendingCount } = usePendingRegistrationCountViewModel(admin)
  const [open, setOpen] = useState(false)
  return (
    <aside className="console-rail" onKeyDown={event => {
      if (event.key === 'Escape') {
        setOpen(false)
        document.getElementById('navigation-toggle')?.focus()
      }
    }}>
      <div className="flex items-center gap-3 px-3 py-2">
        <span className="rounded-md bg-primary p-1.5 text-primary-foreground"><Cpu size={20} /></span>
        <strong className="text-lg tracking-tight">llmlb</strong>
        <span className="font-mono text-xs text-muted-foreground">{version && 'v' + version}</span>
        <button id="navigation-toggle" className="ml-auto p-2 md:hidden" aria-label="Navigation"
          aria-expanded={open} aria-controls="console-nav" onClick={() => setOpen(!open)}>
          {open ? <X size={20} /> : <Menu size={20} />}
        </button>
      </div>
      <nav aria-label="Dashboard" id="console-nav" className={open ? 'block' : 'hidden md:block'}>
        {groups.map(group => (
          <div key={group.title} className="mt-6">
            <h2 className="mb-2 px-3 text-[11px] font-semibold uppercase tracking-widest text-muted-foreground">{group.title}</h2>
            {group.items.filter(item => item.id === 'keys' ? keys : admin || ['overview', 'models', 'orgs', 'settings'].includes(item.id))
              .map(({ id, icon: Icon, label }) => (
                <a key={id} id={id === 'keys' ? 'api-keys-button' : id === 'audit' ? 'audit-log-button' : undefined}
                  aria-label={label} href={'#' + id} onClick={() => setOpen(false)}
                  aria-current={active === id ? 'page' : undefined}>
                  <Icon size={17} aria-hidden />{label}
                  {id === 'users' && pendingCount > 0 && (
                    <Badge className="ml-auto" data-testid="pending-registration-count" aria-label={`${pendingCount} pending registrations`}>{pendingCount}</Badge>
                  )}
                </a>
              ))}
          </div>
        ))}
      </nav>
      <div className="mt-auto hidden border-t px-3 pt-4 text-sm md:block">
        <div className="truncate font-medium">{username}</div>
        <div className="text-xs text-muted-foreground">{admin ? 'Administrator' : 'Viewer'}</div>
      </div>
    </aside>
  )
}
