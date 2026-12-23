import { ManagementSurface } from '@/components/ui/management-surface'
import { useApiKeyModalViewModel } from '@/viewmodels/useApiKeyModalViewModel'
import { ApiKeyTable } from './ApiKeyTable'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Checkbox } from '@/components/ui/checkbox'
import { ScrollArea } from '@/components/ui/scroll-area'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
} from '@/components/ui/dialog'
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
import {
  Key,
  Plus,
  Copy,
  Check,
  Eye,
  EyeOff,
  Loader2,
  RefreshCw,
} from 'lucide-react'

const field = 'h-10 w-full rounded-md border bg-background px-3 text-sm'

interface ApiKeyModalProps {
  inline?: boolean
  open: boolean
  onOpenChange: (open: boolean) => void
}

export function ApiKeyModal({ open, onOpenChange, inline }: ApiKeyModalProps) {
  const {
    isAdmin, createOpen, revokeKey, setRevokeKey, form, setField, organizations, accounts,
    choicesFailed, permissionOptions,
    createdKey, showKey, copiedId, createTriggerRef, createdKeyCodeRef, apiKeys, isLoading, isError,
    isCreating, isRevoking, canCreate, handleMainOpenChange, handleCreateOpenChange,
    handleOpenCreateDialog, handleCopy, handleCreate, handleTogglePermission,
    toggleCreatedKey, handleRefresh, handleRevoke,
  } = useApiKeyModalViewModel({ open, onOpenChange })

  if (!isAdmin || (inline && !open)) return null

  return (
    <>
      <ManagementSurface id="api-keys-modal" inline={inline} open={open} onOpenChange={handleMainOpenChange}
        title={<> <Key className="h-5 w-5" /> API Keys </>}
        description="Issue keys to accounts in their organizations, and revoke them.">

          <div className="space-y-4 py-4">
            {/* Actions */}
            <div className="flex justify-between">
              <Button ref={createTriggerRef} id="create-api-key" onClick={handleOpenCreateDialog}>
                <Plus className="mr-2 h-4 w-4" />
                Create Key
              </Button>
              <Button
                variant="outline"
                size="icon"
                aria-label="Refresh API keys"
                title="Refresh API keys"
                onClick={handleRefresh}
              >
                <RefreshCw className="h-4 w-4" />
              </Button>
            </div>

            {/* Created Key Alert */}
            {createdKey && (
              <div className="rounded-lg border border-success/50 bg-success/10 p-4">
                <p className="text-sm font-medium text-success mb-2">
                  API Key Created Successfully
                </p>
                <p className="text-xs text-muted-foreground mb-2">
                  {"Copy this key now. You won't be able to see it again."}
                </p>
                <div className="flex items-center gap-2">
                  <code
                    ref={createdKeyCodeRef}
                    className="flex-1 rounded bg-muted px-2 py-1 text-xs font-mono break-all"
                  >
                    {showKey === 'created' ? createdKey : '•'.repeat(32)}
                  </code>
                  <Button
                    variant="outline"
                    size="icon"
                    aria-label={
                      showKey === 'created'
                        ? 'Hide API key'
                        : 'Show API key'
                    }
                    onClick={toggleCreatedKey}
                  >
                    {showKey === 'created' ? (
                      <EyeOff className="h-4 w-4" />
                    ) : (
                      <Eye className="h-4 w-4" />
                    )}
                  </Button>
                  <Button
                    id="copy-api-key"
                    variant="outline"
                    size="icon"
                    aria-label="Copy full API key"
                    title="Copy full API key"
                    data-copied={copiedId === 'created' ? 'true' : 'false'}
                    onClick={() => handleCopy(createdKey, 'created')}
                  >
                    {copiedId === 'created' ? (
                      <Check className="h-4 w-4" />
                    ) : (
                      <Copy className="h-4 w-4" />
                    )}
                  </Button>
                </div>
              </div>
            )}

            {/* API Keys Table */}
            <ScrollArea className="h-96 rounded-md border">
              {isLoading ? (
                <div className="flex h-full items-center justify-center">
                  <Loader2 className="h-6 w-6 animate-spin" />
                </div>
              ) : isError ? (
                <p role="alert" className="p-4 text-sm text-destructive">API keys are unavailable. Check your access and refresh.</p>
              ) : !apiKeys || apiKeys.length === 0 ? (
                <div className="flex h-full flex-col items-center justify-center gap-2 text-muted-foreground">
                  <Key className="h-8 w-8" />
                  <p>No API keys</p>
                </div>
              ) : (
                <ApiKeyTable global keys={apiKeys} action="Revoke"
                  canAct={key => key.state !== 'revoked'} onAct={setRevokeKey} />
              )}
            </ScrollArea>
          </div>
      </ManagementSurface>

      {/* Create Key Dialog */}
      <Dialog open={createOpen} onOpenChange={handleCreateOpenChange}>
        <DialogContent
          className="max-w-xl max-h-[80vh] overflow-y-auto border-border bg-card text-card-foreground"
          onCloseAutoFocus={event => {
            if (!createTriggerRef.current) return
            event.preventDefault()
            createTriggerRef.current.focus()
          }}
        >
          <DialogHeader>
            <DialogTitle>Create API Key</DialogTitle>
            <DialogDescription>
              Create a new API key for programmatic access.
            </DialogDescription>
          </DialogHeader>
          <div className="space-y-4 py-4">
            <div className="space-y-2">
              <Label htmlFor="api-key-name">Name</Label>
              <Input id="api-key-name" value={form.name} onChange={(e) => setField('name', e.target.value)} />
            </div>
            <div className="space-y-2">
              <Label htmlFor="key-kind">Kind</Label>
              <select id="key-kind" className={field} aria-describedby="key-kind-hint" value={form.kind} onChange={(e) => setField('kind', e.target.value)}>
                <option value="personal">Personal</option>
                <option value="shared">Shared by the organization</option>
              </select>
              <p id="key-kind-hint" className="text-xs text-muted-foreground">
                {form.kind === 'shared'
                  ? 'Administrators of the organization can stop this key.'
                  : 'Only global administrators can revoke this key. It also stops if your account is disabled or deleted.'}
              </p>
            </div>
            <div className="space-y-2">
              <Label htmlFor="key-organization">Organization</Label>
              <select id="key-organization" className={field} value={form.organizationId} onChange={(e) => setField('organizationId', e.target.value)}>
                <option value="" disabled>Select organization</option>
                {organizations.map(o => <option key={o.id} value={o.id}>{o.label}</option>)}
              </select>
            </div>
            <div className="space-y-2">
              <Label htmlFor="key-account">User</Label>
              <select id="key-account" className={field} value={form.userId} disabled={!form.organizationId} onChange={(e) => setField('userId', e.target.value)}>
                <option value="" disabled>{form.organizationId ? 'Select a member of the organization' : 'Select an organization first'}</option>
                {accounts.map(a => <option key={a.id} value={a.id}>{a.label}</option>)}
              </select>
              {choicesFailed && <p role="alert" className="text-sm text-destructive">Could not load the choices.</p>}
            </div>
            <div className="space-y-2">
              <Label htmlFor="key-expiry">Expires in</Label>
              <select id="key-expiry" className={field} value={form.days} onChange={(e) => setField('days', e.target.value)}>
                <option value="30">30 days</option>
                <option value="90">90 days</option>
                <option value="365">1 year (365 days)</option>
              </select>
            </div>
            <fieldset className="space-y-2">
              <legend className="text-sm font-medium">Access</legend>
              <p className="text-xs text-muted-foreground">Management permissions work only while you remain a global administrator.</p>
              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
                {permissionOptions.map((permission) => (
                  <label
                    key={permission}
                    className="flex items-center gap-2 rounded border border-border/50 bg-background/50 px-2 py-1.5"
                  >
                    <Checkbox
                      checked={form.permissions.includes(permission)}
                      onCheckedChange={(value) => handleTogglePermission(permission, value === true)}
                    />
                    <span className="font-mono text-xs text-foreground">{permission}</span>
                  </label>
                ))}
              </div>
            </fieldset>
          </div>
          <DialogFooter>
            <Button variant="outline" onClick={() => handleCreateOpenChange(false)}>
              Cancel
            </Button>
            <Button
              onClick={handleCreate}
              disabled={!canCreate}
            >
              {isCreating && (
                <Loader2 className="mr-2 h-4 w-4 animate-spin" />
              )}
              Create
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>

      {/* Revoke Confirmation Dialog */}
      <AlertDialog open={!!revokeKey} onOpenChange={() => setRevokeKey(null)}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Revoke API Key</AlertDialogTitle>
            <AlertDialogDescription>
              {revokeKey && `Revoke "${revokeKey.name}" (${revokeKey.key_prefix ?? 'no prefix'}) used by ${revokeKey.userLabel} in ${revokeKey.organizationLabel}? The next request with this key is refused. This action cannot be undone.`}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              disabled={isRevoking}
              onClick={(event) => { event.preventDefault(); handleRevoke() }}
              className="bg-destructive text-destructive-foreground hover:bg-destructive/90"
            >
              {isRevoking && (
                <Loader2 className="mr-2 h-4 w-4 animate-spin" />
              )}
              Revoke
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  )
}
