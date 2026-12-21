import type { ReactNode } from 'react'
import { Dialog, DialogContent, DialogDescription, DialogHeader, DialogTitle } from './dialog'

interface ManagementSurfaceProps {
  open: boolean
  onOpenChange: (open: boolean) => void
  inline?: boolean
  id?: string
  title: ReactNode
  description: string
  children: ReactNode
}

export function ManagementSurface({ inline, open, onOpenChange, id, title, description, children }: ManagementSurfaceProps) {
  if (inline) return (
    <section id={id} className="rounded-lg border bg-card p-5">
      <h2 className="flex items-center gap-2 font-semibold">{title}</h2>
      <p className="mt-1 text-sm text-muted-foreground">{description}</p>
      {children}
    </section>
  )
  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent id={id} className="max-w-3xl max-h-[80vh] overflow-hidden">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">{title}</DialogTitle>
          <DialogDescription>{description}</DialogDescription>
        </DialogHeader>
        {children}
      </DialogContent>
    </Dialog>
  )
}
