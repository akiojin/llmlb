import type { ApiKeyRow } from '@/viewmodels/apiKeyRows'
import { Badge } from '@/components/ui/badge'
import { Button } from '@/components/ui/button'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'

interface ApiKeyTableProps {
  keys: ApiKeyRow[]
  /** Adds the columns that only a global administrator sees. */
  global?: boolean
  action: string
  canAct: (key: ApiKeyRow) => boolean
  onAct: (key: ApiKeyRow) => void
}

export function ApiKeyTable({ keys, global, action, canAct, onAct }: ApiKeyTableProps) {
  return (
    <Table className="[&_td]:px-2 [&_th]:px-2">
      <TableHeader>
        <TableRow>
          <TableHead>Name</TableHead>
          <TableHead>State</TableHead>
          <TableHead>Kind</TableHead>
          <TableHead>User</TableHead>
          {global && <TableHead>Organization</TableHead>}
          <TableHead>Issuer</TableHead>
          <TableHead>Access</TableHead>
          <TableHead>Created</TableHead>
          <TableHead>Expires</TableHead>
          <TableHead>Last used</TableHead>
          <TableHead className="text-right">Actions</TableHead>
        </TableRow>
      </TableHeader>
      <TableBody>
        {keys.map(key => (
          <TableRow key={key.id}>
            <TableCell className="min-w-32 [overflow-wrap:anywhere]">
              <span className="font-medium">{key.name}</span>
              <span className="block font-mono text-xs text-muted-foreground" title="Key prefix">{key.key_prefix ?? '—'}</span>
            </TableCell>
            <TableCell><Badge variant={key.state === 'active' ? 'outline' : 'destructive'}>{key.stateLabel}</Badge></TableCell>
            <TableCell>{key.kindLabel}</TableCell>
            <TableCell className="min-w-32 [overflow-wrap:anywhere]">{key.userLabel}</TableCell>
            {global && <TableCell className="min-w-28 [overflow-wrap:anywhere]">{key.organizationLabel}</TableCell>}
            <TableCell className="min-w-28 [overflow-wrap:anywhere]">{key.issuerLabel}</TableCell>
            <TableCell>
              <div className="flex min-w-32 flex-wrap gap-1">
                {key.permissions.map(permission => <Badge key={permission} variant="secondary">{permission}</Badge>)}
              </div>
            </TableCell>
            <TableCell className="whitespace-nowrap text-sm text-muted-foreground">{key.createdLabel}</TableCell>
            <TableCell className="whitespace-nowrap text-sm text-muted-foreground" title={key.expiresTitle}>{key.expiresLabel}</TableCell>
            <TableCell className="whitespace-nowrap text-sm text-muted-foreground">{key.lastUsedLabel}</TableCell>
            <TableCell className="text-right">
              {canAct(key) && (
                <Button variant="outline" size="sm" aria-label={`${action} ${key.name}`} onClick={() => onAct(key)}>{action}</Button>
              )}
            </TableCell>
          </TableRow>
        ))}
      </TableBody>
    </Table>
  )
}
