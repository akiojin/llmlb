import { useOrganizationKeysViewModel } from '@/viewmodels/useOrganizationKeysViewModel'
import { ApiKeyTable } from './ApiKeyTable'
import { Button } from '@/components/ui/button'
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from '@/components/ui/alert-dialog'
import { Key, RefreshCw } from 'lucide-react'

export function OrganizationKeys({ account, active }: { account: string; active: boolean }) {
  const {
    organizations, organization, select, keys, isLoading, isError, refresh,
    isStoppable, stopKey, askStop, isStopping, handleStop,
  } = useOrganizationKeysViewModel(account, active)

  if (!active) return null

  return (
    <section id="organization-api-keys" className="space-y-4 rounded-lg border bg-card p-5">
      <div className="flex flex-wrap items-end justify-between gap-3">
        <div>
          <h2 className="flex items-center gap-2 font-semibold"><Key className="h-5 w-5" /> API Keys</h2>
          <p className="mt-1 text-sm text-muted-foreground">
            Global administrators issue keys. You can stop active shared keys of your organization.
          </p>
        </div>
        <Button variant="outline" size="icon" aria-label="Refresh API keys" onClick={refresh}>
          <RefreshCw className="h-4 w-4" />
        </Button>
      </div>
      {organization && (
        <label className="block max-w-sm text-sm">Organization
          <select className="h-10 w-full rounded-md border bg-background px-3 text-sm" value={organization.id}
            onChange={event => select(event.target.value)}>
            {organizations.map(o => <option key={o.id} value={o.id}>{o.name}</option>)}
          </select>
        </label>
      )}
      {isLoading ? <p role="status">Loading API keys…</p>
        : isError ? <p role="alert">API keys are unavailable. Check your access and refresh.</p>
          : !organization ? <p>You do not administer any organization.</p>
            : !keys?.length ? <p>No API keys</p>
              : <ApiKeyTable keys={keys} action="Stop" canAct={isStoppable} onAct={askStop} />}
      <AlertDialog open={!!stopKey} onOpenChange={open => { if (!open) askStop(null) }}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Stop API Key</AlertDialogTitle>
            <AlertDialogDescription>
              {stopKey && `Stop "${stopKey.name}" (${stopKey.key_prefix ?? 'no prefix'}) of ${organization?.name}? The next request with this key is refused. This action cannot be undone.`}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction disabled={isStopping}
              className="bg-destructive text-destructive-foreground hover:bg-destructive/90"
              onClick={event => { event.preventDefault(); handleStop() }}>
              Stop
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </section>
  )
}
