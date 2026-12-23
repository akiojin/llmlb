import { Loader2 } from 'lucide-react'
import { Button } from '@/components/ui/button'
import { Label } from '@/components/ui/label'
import type { UpdateChannel } from '@/lib/api/system'
import { useUpdateChannelSettingsViewModel } from '@/viewmodels/useUpdateChannelSettingsViewModel'

const CHANNELS: { value: UpdateChannel; name: string; description: string }[] = [
  { value: 'stable', name: 'Stable', description: 'Offers stable releases only.' },
  {
    value: 'release_candidates',
    name: 'Release candidates',
    description: 'Also offers release candidates, which have not been fully tested.',
  },
]

export function UpdateChannelSettings() {
  const { channel, loadError, refetch, saveError, isSaving, canSave, choose, handleSave } =
    useUpdateChannelSettingsViewModel()

  return (
    <section className="mb-6 space-y-3 rounded-lg border bg-card p-5" aria-labelledby="update-channel-heading">
      <div>
        <h2 id="update-channel-heading" className="font-semibold">Update channel</h2>
        <p className="text-sm text-muted-foreground">
          Decides which releases this llmlb offers as updates. Returning to Stable does not install an older version.
        </p>
      </div>
      {loadError ? (
        <div className="flex flex-wrap items-center gap-3">
          <p role="alert" className="text-sm text-destructive">Failed to load the update channel</p>
          <Button variant="outline" onClick={() => refetch()}>Retry</Button>
        </div>
      ) : channel && (
        <form
          className="space-y-3"
          onSubmit={(event) => {
            event.preventDefault()
            if (canSave) handleSave()
          }}
        >
          <div role="radiogroup" aria-labelledby="update-channel-heading" className="grid gap-3 sm:grid-cols-2">
            {CHANNELS.map(({ value, name, description }) => (
              <Label
                key={value}
                className={`flex cursor-pointer items-start gap-3 rounded-lg border p-3 ${channel === value ? 'border-primary bg-primary/5' : 'border-border'}`}
              >
                <input
                  type="radio"
                  name="updateChannel"
                  value={value}
                  checked={channel === value}
                  disabled={isSaving}
                  onChange={() => choose(value)}
                  className="mt-0.5 accent-primary"
                />
                <span className="space-y-1">
                  <span className="block">{name}</span>{' '}
                  <span className="block text-sm font-normal leading-normal text-muted-foreground">{description}</span>
                </span>
              </Label>
            ))}
          </div>
          {saveError && <p role="alert" className="text-sm text-destructive">{saveError}</p>}
          <Button type="submit" disabled={!canSave}>
            {isSaving && <Loader2 className="mr-2 h-4 w-4 animate-spin" />}
            Save update channel
          </Button>
        </form>
      )}
    </section>
  )
}
