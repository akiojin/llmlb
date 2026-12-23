import { useCredentialCopy } from './useCredentialCopy'
import { queryKeys } from '@/lib/queryKeys'
import { useState, useRef, type RefObject } from 'react'
import { useQuery, useMutation, useQueryClient } from '@tanstack/react-query'
import {
  apiKeysApi,
  type ApiKey,
  type ApiKeyKind,
  type ApiKeyPermission,
  type CreateApiKeyRequest,
  type CreateApiKeyResponse,
} from '@/lib/api'
import { organizationsApi } from '@/lib/api/organizations'
import { useAuth } from '@/hooks/useAuth'
import { toApiKeyRow, type ApiKeyRow } from './apiKeyRows'
import {
  copyToClipboard,
  selectTextForManualCopy,
  cleanupManualCopyBuffer,
} from '@/lib/utils'
import { toast } from '@/hooks/use-toast'

interface ApiKeyModalOptions {
  open: boolean
  onOpenChange: (open: boolean) => void
}

export interface Choice {
  id: string
  label: string
}

/** What a global administrator decides when issuing a key. */
export interface ApiKeyForm {
  name: string
  kind: ApiKeyKind
  organizationId: string
  userId: string
  days: string
  permissions: ApiKeyPermission[]
}

export interface ApiKeyModalViewModel {
  isAdmin: boolean
  createOpen: boolean
  revokeKey: ApiKeyRow | null
  setRevokeKey: (key: ApiKeyRow | null) => void
  form: ApiKeyForm
  setField: (field: 'name' | 'kind' | 'organizationId' | 'userId' | 'days', value: string) => void
  organizations: Choice[]
  accounts: Choice[]
  choicesFailed: boolean
  permissionOptions: ApiKeyPermission[]
  createdKey: string | null
  showKey: string | null
  copiedId: string | null
  createTriggerRef: RefObject<HTMLButtonElement | null>
  createdKeyCodeRef: RefObject<HTMLElement | null>
  apiKeys: ApiKeyRow[] | undefined
  isLoading: boolean
  isError: boolean
  isCreating: boolean
  isRevoking: boolean
  canCreate: boolean
  handleMainOpenChange: (open: boolean) => void
  handleCreateOpenChange: (open: boolean) => void
  handleOpenCreateDialog: () => void
  handleCopy: (text: string, id: string) => Promise<void>
  handleCreate: () => void
  handleTogglePermission: (permission: ApiKeyPermission, checked: boolean) => void
  toggleCreatedKey: () => void
  handleRefresh: () => void
  handleRevoke: () => void
}

const EMPTY_FORM: ApiKeyForm = {
  name: '', kind: 'personal', organizationId: '', userId: '', days: '90',
  permissions: ['openai.inference', 'openai.models.read'],
}

const PERMISSION_OPTIONS: ApiKeyPermission[] = [
  'openai.inference',
  'openai.models.read',
  'endpoints.read',
  'endpoints.manage',
  'api_keys.manage',
  'users.manage',
  'models.manage',
  'registry.read',
  'logs.read',
  'metrics.read',
]

/** API-key state and commands; plaintext stays outside the query cache. */
export function useApiKeyModalViewModel({ open, onOpenChange }: ApiKeyModalOptions): ApiKeyModalViewModel {
  const { user } = useAuth()
  const isAdmin = user?.role === 'admin'
  const queryClient = useQueryClient()
  const [createOpen, setCreateOpen] = useState(false)
  const [revokeKey, setRevokeKey] = useState<ApiKeyRow | null>(null)
  const [form, setForm] = useState(EMPTY_FORM)
  const [createdKey, setCreatedKey] = useState<string | null>(null)
  const [showKey, setShowKey] = useState<string | null>(null)
  const [copiedId, setCopiedId] = useState<string | null>(null)
  const createTriggerRef = useRef<HTMLButtonElement>(null)
  const createdKeyCodeRef = useRef<HTMLElement | null>(null)

  // Fetch API keys
  const {
    data: apiKeys,
    isLoading,
    isError,
    refetch,
  } = useQuery({
    queryKey: queryKeys.apiKeys(),
    queryFn: apiKeysApi.list,
    enabled: open && isAdmin,
    gcTime: 0,
    // Plaintext keys are only shown once at creation time. We must not auto-refresh
    // this query while the modal is open, otherwise it becomes unclear whether the
    // key is still "copyable".
    refetchInterval: false,
    refetchOnWindowFocus: false,
  })

  const choosing = open && isAdmin && createOpen
  const organizations = useQuery({
    queryKey: queryKeys.organizationChoices(), enabled: choosing, gcTime: 0,
    queryFn: ({ signal }) => organizationsApi.list(signal),
  })
  // Only accounts that belong to the selected organization can use its keys.
  const accounts = useQuery({
    queryKey: queryKeys.accountChoices(form.organizationId), gcTime: 0,
    enabled: choosing && !!form.organizationId,
    queryFn: ({ signal }) => organizationsApi.members(form.organizationId, signal),
  })

  const clearCreatedKeyState = () => {
    setCreatedKey(null)
    setShowKey(null)
    setCopiedId(null)
    cleanupManualCopyBuffer()
  }

  const resetCreateForm = () => {
    setForm(EMPTY_FORM)
  }

  // Clear displayed credentials on departure, but keep results that arrive later.
  const [wasOpen, setWasOpen] = useState(open)
  if (wasOpen !== open) {
    setWasOpen(open)
    if (!open) {
      setCreatedKey(null)
      setShowKey(null)
      setCopiedId(null)
      setCreateOpen(false)
      setRevokeKey(null)
      resetCreateForm()
    }
  }

  const beginCopy = useCredentialCopy(open ? createdKey : null)

  const handleMainOpenChange = (nextOpen: boolean) => {
    if (!nextOpen) {
      clearCreatedKeyState()
    }
    onOpenChange(nextOpen)
  }

  const handleCreateOpenChange = (nextOpen: boolean) => {
    if (!nextOpen) {
      resetCreateForm()
    }
    setCreateOpen(nextOpen)
  }

  const handleOpenCreateDialog = () => {
    resetCreateForm()
    setCreateOpen(true)
  }

  const selectCreatedKeyForManualCopy = (text: string) => {
    if (typeof window === 'undefined' || typeof document === 'undefined') {
      return
    }

    const selection = window.getSelection()
    if (selection && createdKeyCodeRef.current) {
      const range = document.createRange()
      range.selectNodeContents(createdKeyCodeRef.current)
      selection.removeAllRanges()
      selection.addRange(range)
      return
    }

    selectTextForManualCopy(text)
  }

  // Create API key mutation
  const createMutation = useMutation({
    mutationFn: (data: CreateApiKeyRequest) => apiKeysApi.create(data),
    onSuccess: ({ key, ...created }: CreateApiKeyResponse) => {
      // Update list without refetching, so the "created key" stays visible/copyable
      // until the user explicitly refreshes or closes the modal.
      queryClient.setQueryData(queryKeys.apiKeys(), (old?: ApiKey[]) => {
        const next = Array.isArray(old) ? old : []
        return [created, ...next.filter((k) => k.id !== created.id)]
      })

      setCreatedKey(key)
      setShowKey(null)
      setCopiedId(null)
      resetCreateForm()
      setCreateOpen(false)
      toast({ title: 'API key created' })
    },
    onError: (error) => {
      toast({
        title: 'Failed to create API key',
        description: error instanceof Error ? error.message : 'Unknown error',
        variant: 'destructive',
      })
    },
  })

  // Revoke API key mutation. The key stays in the list as revoked.
  const revokeMutation = useMutation({
    mutationFn: (id: string) => apiKeysApi.revoke(id),
    onSuccess: () => {
      toast({ title: 'API key revoked' })
    },
    onError: (error) => {
      toast({
        title: 'Failed to revoke API key',
        description: error instanceof Error ? error.message : 'Unknown error',
        variant: 'destructive',
      })
    },
    onSettled: () => {
      setRevokeKey(null)
      void queryClient.invalidateQueries({ queryKey: queryKeys.apiKeys() })
    },
  })

  const handleCopy = async (text: string, id: string) => {
    const signal = beginCopy()
    try {
      const { method } = await copyToClipboard(text, signal)
      if (signal.aborted) return
      if (method !== 'manual') {
        setCopiedId(id)
        setTimeout(() => { if (!signal.aborted) setCopiedId(null) }, 2000)
        toast({ title: 'Copied full API key' })
        return
      }

      setCopiedId(null)
      if (id === 'created') {
        setShowKey('created')
        window.setTimeout(() => { if (!signal.aborted) selectCreatedKeyForManualCopy(text) }, 0)
      } else {
        selectTextForManualCopy(text)
      }
      toast({
        title: 'Auto copy unavailable',
        description: 'Press Ctrl+C to copy the selected value.',
      })
    } catch {
      if (signal.aborted) return
      toast({ title: 'Failed to copy', variant: 'destructive' })
    }
  }

  const handleCreate = () => createMutation.mutate({
    name: form.name.trim(),
    kind: form.kind,
    user_id: form.userId,
    organization_id: form.organizationId,
    permissions: form.permissions,
    expires_in_days: Number(form.days),
  })

  const setField: ApiKeyModalViewModel['setField'] = (field, value) => setForm((prev) => ({
    ...prev,
    [field]: value,
    // The account was chosen among the members of the previous organization.
    ...(field === 'organizationId' ? { userId: '' } : {}),
  }))

  const handleTogglePermission = (permission: ApiKeyPermission, checked: boolean) => setForm((prev) => ({
    ...prev,
    permissions: PERMISSION_OPTIONS.filter((option) =>
      option === permission ? checked : prev.permissions.includes(option)),
  }))

  return {
    isAdmin, createOpen, revokeKey, setRevokeKey, form, setField,
    organizations: organizations.data?.organizations
      .filter((org) => org.state === 'active').map((org) => ({ id: org.id, label: org.name })) ?? [],
    accounts: accounts.data?.members.filter((member) => !member.disabled).map((member) => ({
      id: member.user_id, label: member.username + (member.service ? ' (service account)' : ''),
    })) ?? [],
    choicesFailed: organizations.isError || accounts.isError,
    permissionOptions: PERMISSION_OPTIONS,
    createdKey, showKey, copiedId, createTriggerRef, createdKeyCodeRef,
    isLoading, isError, isCreating: createMutation.isPending, isRevoking: revokeMutation.isPending,
    canCreate: !createMutation.isPending && !!form.name.trim() && !!form.organizationId && !!form.userId
      && form.permissions.length > 0,
    // Never keep showing a list that this account can no longer read.
    apiKeys: isAdmin && !isError ? apiKeys?.map(toApiKeyRow) : undefined,
    handleMainOpenChange, handleCreateOpenChange, handleOpenCreateDialog,
    handleCopy, handleCreate, handleTogglePermission,
    toggleCreatedKey: () => setShowKey(showKey === 'created' ? null : 'created'),
    handleRefresh: () => { clearCreatedKeyState(); void refetch() },
    handleRevoke: () => { if (revokeKey) revokeMutation.mutate(revokeKey.id) },
  }
}
