import { Loader2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { usePublicUrlSettingsViewModel } from '@/viewmodels/usePublicUrlSettingsViewModel'

export function PublicUrlSettings() {
  const {
    isLoaded, loadError, refetch, value, status, lastError, saveError, isSaving, canSave, edit, handleSave,
  } = usePublicUrlSettingsViewModel()

  return (
    <section className="space-y-3 rounded-lg border bg-card p-5" aria-labelledby="public-url-heading">
      <div>
        <h2 id="public-url-heading" className="font-semibold">Password reset by email</h2>
        <p className="text-sm text-muted-foreground">
          The address users open this dashboard with. Mailed links always start with it.
        </p>
      </div>
      {loadError ? (
        <div className="flex flex-wrap items-center gap-3">
          <p role="alert" className="text-sm text-destructive">Failed to load the public URL</p>
          <Button variant="outline" onClick={() => refetch()}>Retry</Button>
        </div>
      ) : isLoaded && (
        <form
          className="space-y-2"
          onSubmit={(event) => {
            event.preventDefault()
            if (canSave) handleSave()
          }}
        >
          <Label htmlFor="public-url">Public URL</Label>
          <div className="flex flex-wrap gap-2">
            <Input
              id="public-url"
              className="min-w-0 flex-1 basis-64"
              inputMode="url"
              autoComplete="off"
              spellCheck={false}
              placeholder="https://llmlb.example.com"
              value={value}
              disabled={isSaving}
              aria-invalid={saveError !== null}
              aria-describedby={saveError ? 'public-url-error' : 'public-url-status'}
              onChange={(event) => edit(event.target.value)}
            />
            <Button type="submit" disabled={!canSave}>
              {isSaving && <Loader2 className="mr-2 h-4 w-4 animate-spin" />}
              Save public URL
            </Button>
          </div>
          {saveError && <p id="public-url-error" role="alert" className="text-sm text-destructive">{saveError}</p>}
          <p id="public-url-status" className="text-sm text-muted-foreground">{status}</p>
          {lastError && <p className="break-words text-sm text-destructive">{`Last delivery failure: ${lastError}`}</p>}
        </form>
      )}
    </section>
  )
}
