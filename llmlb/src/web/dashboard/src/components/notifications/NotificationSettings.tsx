import { useState } from 'react'
import { Button } from '@/components/ui/button'
import { NotificationSettingsModal } from './NotificationSettingsModal'

export function NotificationSettings() {
  const [open, setOpen] = useState(false)
  return (
    <section className="flex flex-wrap items-center justify-between gap-3 rounded-lg border bg-card p-5">
      <h2 className="font-semibold">Operational notifications</h2>
      <Button variant="outline" onClick={() => setOpen(true)}>Notifications</Button>
      <NotificationSettingsModal open={open} onOpenChange={setOpen} />
    </section>
  )
}
