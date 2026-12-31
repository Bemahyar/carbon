import { invoke } from '@tauri-apps/api/core'
import { lazy, Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'

import { FlagIcon } from '@/FlagIcon'
import {
  AlertIcon,
  ArrowDownIcon,
  ArrowUpIcon,
  CancelIcon,
  ChevronDownIcon,
  ClipboardIcon,
  CopyIcon,
  DeleteIcon,
  HomeIcon,
  InfoIcon,
  LinkIcon,
  MoreVerticalIcon,
  PowerIcon,
  QrCodeIcon,
  RefreshIcon,
  SearchIcon,
  SlidersIcon,
  ZapIcon,
} from '@/Icons'
import { Button, SegmentedControl, TextInput, ToastHost, ToggleSwitch, toast } from '@/ui'

const QrScannerModal = lazy(() =>
  import('@/QrScannerModal').then((m) => ({ default: m.QrScannerModal })),
)

type ProxyMode = 'SystemProxy' | 'Tun' | 'LocalOnly'
type ThemeMode = 'PitchBlack' | 'Dark' | 'Light'

interface Profile {
  name: string
  uri: string
  protocol: string
  server: string
  port: number
  ping_ms: number | null
  sub_url: string | null
  country: string
  security: string
  transport: string
  sni: string
}

interface SubInfo {
  url: string
  title: string
  upload: number
  download: number
  total: number
  expire: number
}

interface AppConfig {
  profiles: Profile[]
  subscriptions: string[]
  sub_infos: SubInfo[]
  selected_index: number | null
  proxy_mode: ProxyMode
  local_port: number
  bypass_iran: boolean
  bypass_rules: string[]
  theme: ThemeMode
}

interface BackendState {
  config: AppConfig
  running: boolean
  status: string
  connected_secs: number | null
  real_ping_ms: number | null
  last_error: string | null
  error_hint: string | null
  logs: string[]
}

interface TrafficSnapshot {
  down_bps: number
  up_bps: number
  session_down: number
  session_up: number
}

interface ServerGroup {
  key: string
  subUrl: string | null
  title: string
  info?: SubInfo
  bestPing: number | null
  infoNotices: string[]
  items: { profile: Profile; index: number }[]
}

const DEFAULT_STATE: BackendState = {
  config: {
    profiles: [],
    subscriptions: [],
    sub_infos: [],
    selected_index: null,
    proxy_mode: 'SystemProxy',
    local_port: 10808,
    bypass_iran: true,
    bypass_rules: [],
    theme: 'PitchBlack',
  },
  running: false,
  status: 'Ready',
  connected_secs: null,
  real_ping_ms: null,
  last_error: null,
  error_hint: null,
  logs: [],
}

function applyDomTheme(mode: ThemeMode) {
  const root = document.documentElement
  const body = document.body
  const isDark = mode !== 'Light'
  const bg = mode === 'PitchBlack' ? '#09090b' : mode === 'Dark' ? '#141416' : '#f6f6f7'

  root.classList.toggle('dark', isDark)
  root.classList.toggle('pitch-black', mode === 'PitchBlack')
  root.style.colorScheme = isDark ? 'dark' : 'light'
  root.style.backgroundColor = bg
  body.style.backgroundColor = bg
  try {
    localStorage.setItem('carbon_theme', mode)
  } catch {}
}

function formatUptime(secs: number): string {
  const h = Math.floor(secs / 3600)
  const m = Math.floor((secs % 3600) / 60)
  const s = secs % 60
  return [h, m, s].map((v) => String(v).padStart(2, '0')).join(':')
}

function formatBytes(bytes: number): string {
  const gb = 1024 * 1024 * 1024
  const mb = 1024 * 1024
  const kb = 1024
  if (bytes >= gb) return `${(bytes / gb).toFixed(2)} GB`
  if (bytes >= mb) return `${(bytes / mb).toFixed(1)} MB`
  if (bytes >= kb) return `${Math.round(bytes / kb)} KB`
  return `${bytes} B`
}

function formatSpeed(bps: number): string {
  const mb = 1024 * 1024
  const kb = 1024
  if (bps >= mb) return `${(bps / mb).toFixed(2)} MB/s`
  if (bps >= kb) return `${(bps / kb).toFixed(1)} KB/s`
  return `${bps} B/s`
}

function formatExpire(expire: number): string | null {
  if (!expire) return null
  const now = Math.floor(Date.now() / 1000)
  if (expire <= now) return 'Expired'
  const days = Math.floor((expire - now) / 86400)
  return days === 0 ? '< 1d' : `${days}d left`
}

function cleanName(name: string): string {
  return name.replace(/[\u{1F1E6}-\u{1F1FF}\uFE0F]/gu, '').trim() || name
}

function isInfoProfile(p: Profile): boolean {
  const host = (p.server || '').trim().toLowerCase()
  if (host === '127.0.0.1' || host === '0.0.0.0' || host === 'localhost') return true
  const name = p.name || ''
  if (/[⏳📅📊]/.test(name)) return true
  if (/\b\d+(?:\.\d+)?\s*(?:gb|mb|tb)\b/i.test(name)) return true
  if (/(?:∞\s*d|expire|remaining|traffic|انقضا|حجم|باقی.?مانده)/i.test(name)) return true
  return false
}

function subDisplayName(url: string, info?: SubInfo): string {
  if (info?.title?.trim()) return info.title.trim()
  try {
    return new URL(url).hostname
  } catch {
    return 'Subscription'
  }
}

function pingColorCls(ms: number | null): string {
  if (ms === null) return ''
  return ms < 200
    ? 'text-emerald-600 dark:text-emerald-400'
    : ms < 550
      ? 'text-amber-600 dark:text-amber-400'
      : 'text-rose-600 dark:text-rose-400'
}

function UptimeText({
  running,
  baseSecs,
  pingMs,
}: {
  running: boolean
  baseSecs: number | null
  pingMs: number | null
}) {
  const [secs, setSecs] = useState(baseSecs ?? 0)

  useEffect(() => {
    setSecs(baseSecs ?? 0)
  }, [baseSecs, running])

  useEffect(() => {
    if (!running) return
    const id = window.setInterval(() => {
      if (!document.hidden) setSecs((s) => s + 1)
    }, 1000)
    return () => window.clearInterval(id)
  }, [running])

  return (
    <>
      {formatUptime(secs)}
      {pingMs !== null ? ` · ${pingMs} ms` : ''}
    </>
  )
}

function LiveTrafficCard({
  running,
  proxyMode,
  bypassIran,
  cardCls,
  subBoxCls,
  borderCls,
  mutedText,
  onModeChange,
  onBypassChange,
}: {
  running: boolean
  proxyMode: ProxyMode
  bypassIran: boolean
  cardCls: string
  subBoxCls: string
  borderCls: string
  mutedText: string
  onModeChange: (mode: string) => void
  onBypassChange: (checked: boolean) => void
}) {
  const [traffic, setTraffic] = useState<TrafficSnapshot>({
    down_bps: 0,
    up_bps: 0,
    session_down: 0,
    session_up: 0,
  })

  useEffect(() => {
    if (!running) {
      setTraffic((prev) => ({ ...prev, down_bps: 0, up_bps: 0 }))
      return
    }
    let cancelled = false
    const poll = async () => {
      if (document.hidden) return
      try {
        const snap = await invoke<TrafficSnapshot>('get_traffic')
        if (!cancelled) setTraffic(snap)
      } catch {}
    }
    void poll()
    const id = window.setInterval(() => {
      void poll()
    }, 1000)
    return () => {
      cancelled = true
      window.clearInterval(id)
    }
  }, [running])

  return (
    <section className={`flex flex-col gap-3 rounded-xl border p-3.5 ${cardCls}`}>
      <div className="grid grid-cols-2 gap-2">
        <div className={`flex flex-col gap-0.5 rounded-lg border px-2.5 py-2 ${subBoxCls}`}>
          <span className={`flex items-center gap-1 text-[10px] font-medium uppercase tracking-wider ${mutedText}`}>
            <ArrowDownIcon className="size-3" />
            Download
          </span>
          <span className="font-mono text-xs font-semibold tabular-nums">
            {running ? formatSpeed(traffic.down_bps) : '0 B/s'}
          </span>
          <span className={`font-mono text-[10px] tabular-nums ${mutedText}`}>
            {formatBytes(traffic.session_down)}
          </span>
        </div>

        <div className={`flex flex-col gap-0.5 rounded-lg border px-2.5 py-2 ${subBoxCls}`}>
          <span className={`flex items-center gap-1 text-[10px] font-medium uppercase tracking-wider ${mutedText}`}>
            <ArrowUpIcon className="size-3" />
            Upload
          </span>
          <span className="font-mono text-xs font-semibold tabular-nums">
            {running ? formatSpeed(traffic.up_bps) : '0 B/s'}
          </span>
          <span className={`font-mono text-[10px] tabular-nums ${mutedText}`}>
            {formatBytes(traffic.session_up)}
          </span>
        </div>
      </div>

      <div className={`flex flex-col gap-2.5 border-t pt-3 ${borderCls}`}>
        <div className="flex items-center justify-between gap-2">
          <span className={`text-xs font-medium ${mutedText}`}>Routing</span>
          <SegmentedControl
            aria-label="Quick routing mode"
            value={proxyMode}
            onValueChange={onModeChange}
            options={[
              { value: 'SystemProxy', label: 'System' },
              { value: 'Tun', label: 'TUN' },
              { value: 'LocalOnly', label: 'Local' },
            ]}
          />
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className={`text-xs font-medium ${mutedText}`}>Bypass .ir &amp; LAN</span>
          <button
            type="button"
            role="switch"
            aria-checked={bypassIran}
            onClick={() => onBypassChange(!bypassIran)}
            className={`cursor-pointer rounded-md border px-2 py-0.5 text-[11px] font-medium transition-colors ${
              bypassIran
                ? 'border-emerald-500/35 bg-emerald-500/10 text-emerald-600 dark:text-emerald-400'
                : 'border-neutral-200 bg-neutral-100 text-neutral-500 hover:text-neutral-700 dark:border-white/10 dark:bg-white/[0.04] dark:text-neutral-400'
            }`}
          >
            {bypassIran ? 'Direct On' : 'Off'}
          </button>
        </div>
      </div>
    </section>
  )
}

function loadCachedState(): BackendState {
  try {
    const raw = localStorage.getItem('carbon_boot_cache')
    if (raw) {
      const cfg = JSON.parse(raw) as AppConfig
      if (cfg && Array.isArray(cfg.profiles)) {
        return { ...DEFAULT_STATE, config: { ...DEFAULT_STATE.config, ...cfg } }
      }
    }
  } catch {}
  return DEFAULT_STATE
}

export default function App() {
  const [state, setState] = useState<BackendState>(loadCachedState)
  const [view, setView] = useState<'home' | 'settings'>('home')
  const [importText, setImportText] = useState('')
  const [bypassInput, setBypassInput] = useState('')
  const [searchOpen, setSearchOpen] = useState(false)
  const [searchQuery, setSearchQuery] = useState('')
  const [collapsedGroups, setCollapsedGroups] = useState<Record<string, boolean>>({})
  const [connecting, setConnecting] = useState(false)
  const [busy, setBusy] = useState(false)
  const [pinging, setPinging] = useState(false)
  const [menuOpen, setMenuOpen] = useState(false)
  const [qrOpen, setQrOpen] = useState(false)

  const menuRef = useRef<HTMLDivElement | null>(null)
  const mainScrollRef = useRef<HTMLDivElement | null>(null)

  const syncState = useCallback(async () => {
    try {
      const next = await invoke<BackendState>('get_state')
      applyDomTheme(next.config.theme)
      setState(next)
      try {
        localStorage.setItem('carbon_boot_cache', JSON.stringify(next.config))
      } catch {}
    } catch {
      // ignore boot errors
    }
  }, [])

  useEffect(() => {
    void syncState()
  }, [syncState])

  useEffect(() => {
    if (!state.running) return
    const id = window.setInterval(() => {
      if (!document.hidden) void syncState()
    }, 15000)
    const onVis = () => {
      if (!document.hidden) void syncState()
    }
    document.addEventListener('visibilitychange', onVis)
    return () => {
      window.clearInterval(id)
      document.removeEventListener('visibilitychange', onVis)
    }
  }, [state.running, syncState])

  const theme = state.config.theme
  const isDark = theme !== 'Light'

  useLayoutEffect(() => {
    applyDomTheme(theme)
  }, [theme])

  useEffect(() => {
    if (!menuOpen) return
    const handlePointerDown = (e: MouseEvent) => {
      if (menuRef.current && !menuRef.current.contains(e.target as Node)) {
        setMenuOpen(false)
      }
    }
    const handleKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setMenuOpen(false)
    }
    document.addEventListener('mousedown', handlePointerDown)
    window.addEventListener('keydown', handleKey)
    return () => {
      document.removeEventListener('mousedown', handlePointerDown)
      window.removeEventListener('keydown', handleKey)
    }
  }, [menuOpen])

  const importRawValue = useCallback(
    async (raw: string, sourceLabel?: string) => {
      const clean = raw.trim()
      if (!clean || busy) return
      setBusy(true)
      try {
        const res = await invoke<{ state: BackendState; count: number }>('import_link', {
          input: clean,
        })
        setState(res.state)
        setImportText('')
        toast.success(
          sourceLabel
            ? `${sourceLabel}: imported ${res.count} server(s)`
            : `Imported ${res.count} server(s)`,
        )
      } catch (err) {
        toast.error('Import failed', { description: String(err) })
      } finally {
        setBusy(false)
      }
    },
    [busy],
  )

  useEffect(() => {
    const onGlobalPaste = (e: ClipboardEvent) => {
      if (qrOpen) return
      const target = e.target as HTMLElement | null
      const tag = target?.tagName?.toLowerCase()
      if (tag === 'input' || tag === 'textarea' || target?.isContentEditable) return

      const items = e.clipboardData?.items
      if (items) {
        for (const item of Array.from(items)) {
          if (item.type.startsWith('image/')) {
            const blob = item.getAsFile()
            if (blob) {
              e.preventDefault()
              void import('@/QrScannerModal')
                .then(({ decodeQrFromBlob }) => decodeQrFromBlob(blob))
                .then((decoded) => {
                  if (decoded) {
                    void importRawValue(decoded, 'QR Paste')
                  } else {
                    toast.warning('No QR code found in pasted image')
                  }
                })
              return
            }
          }
        }
      }

      const text = e.clipboardData?.getData('text')?.trim()
      if (text) {
        e.preventDefault()
        void importRawValue(text, 'Pasted')
      }
    }

    window.addEventListener('paste', onGlobalPaste)
    return () => window.removeEventListener('paste', onGlobalPaste)
  }, [qrOpen, importRawValue])

  const handlePasteFromClipboard = async () => {
    setMenuOpen(false)
    try {
      if (navigator.clipboard?.read) {
        try {
          const clipItems = await navigator.clipboard.read()
          for (const ci of clipItems) {
            const imgType = ci.types.find((t) => t.startsWith('image/'))
            if (imgType) {
              const blob = await ci.getType(imgType)
              const { decodeQrFromBlob } = await import('@/QrScannerModal')
              const decoded = await decodeQrFromBlob(blob)
              if (decoded) {
                await importRawValue(decoded, 'QR Paste')
                return
              }
            }
          }
        } catch {
          // fallback to readText
        }
      }
      const text = (await navigator.clipboard.readText()).trim()
      if (!text) {
        toast.warning('Clipboard is empty')
        return
      }
      await importRawValue(text, 'Pasted')
    } catch {
      toast.info('Press Ctrl+V anywhere to paste & import')
    }
  }

  const selected =
    state.config.selected_index !== null
      ? state.config.profiles[state.config.selected_index] ?? null
      : null

  const normalizedQuery = searchQuery.trim().toLowerCase()

  const { serverGroups, totalRealServers } = useMemo(() => {
    const infoMap = new Map<string, SubInfo>()
    for (const s of state.config.sub_infos) {
      infoMap.set(s.url, s)
    }

    const byKey = new Map<string, ServerGroup>()
    const rawItemsByKey = new Map<string, { profile: Profile; index: number }[]>()
    const order: string[] = []

    const ensureGroup = (subUrl: string | null) => {
      const key = subUrl ? `sub:${subUrl}` : 'manual'
      let g = byKey.get(key)
      if (!g) {
        const info = subUrl ? infoMap.get(subUrl) : undefined
        g = {
          key,
          subUrl,
          title: subUrl ? subDisplayName(subUrl, info) : 'Manual Servers',
          info,
          bestPing: null,
          infoNotices: [],
          items: [],
        }
        byKey.set(key, g)
        rawItemsByKey.set(key, [])
        order.push(key)
      }
      return g
    }

    for (const url of state.config.subscriptions) {
      ensureGroup(url)
    }

    state.config.profiles.forEach((profile, index) => {
      const g = ensureGroup(profile.sub_url ?? null)
      rawItemsByKey.get(g.key)!.push({ profile, index })
    })

    let totalReal = 0
    const groups: ServerGroup[] = []

    for (const key of order) {
      const g = byKey.get(key)!
      const rawItems = rawItemsByKey.get(key) ?? []
      if (rawItems.length === 0) continue

      const realItems = rawItems.filter((it) => !isInfoProfile(it.profile))
      const noticeItems =
        realItems.length > 0 ? rawItems.filter((it) => isInfoProfile(it.profile)) : []
      const effectiveItems = realItems.length > 0 ? realItems : rawItems

      g.infoNotices = noticeItems.map((it) => cleanName(it.profile.name))

      const filtered = normalizedQuery
        ? effectiveItems.filter(({ profile: p }) => {
            const hay = `${p.name} ${p.protocol} ${p.country} ${p.server}`.toLowerCase()
            return hay.includes(normalizedQuery)
          })
        : effectiveItems

      if (normalizedQuery && filtered.length === 0) continue

      g.items = filtered
      totalReal += filtered.length

      for (const { profile } of filtered) {
        if (profile.ping_ms !== null) {
          g.bestPing = g.bestPing === null ? profile.ping_ms : Math.min(g.bestPing, profile.ping_ms)
        }
      }
      groups.push(g)
    }

    return { serverGroups: groups, totalRealServers: totalReal }
  }, [state.config.profiles, state.config.subscriptions, state.config.sub_infos, normalizedQuery])

  const selectedGroupKey = useMemo(() => {
    if (selected) {
      return selected.sub_url ? `sub:${selected.sub_url}` : 'manual'
    }
    return serverGroups[0]?.key ?? null
  }, [selected, serverGroups])

  const isGroupOpen = (key: string): boolean => {
    if (normalizedQuery) return true
    if (key in collapsedGroups) return !collapsedGroups[key]
    if (serverGroups.length <= 1) return true
    return key === selectedGroupKey
  }

  const toggleGroup = (key: string) => {
    setCollapsedGroups((prev) => {
      const currentlyOpen =
        key in prev ? !prev[key] : serverGroups.length <= 1 || key === selectedGroupKey
      return { ...prev, [key]: currentlyOpen }
    })
  }

  const allGroupsOpen = serverGroups.length > 0 && serverGroups.every((g) => isGroupOpen(g.key))

  const toggleAllGroups = () => {
    const nextCollapsed = allGroupsOpen
    const next: Record<string, boolean> = {}
    for (const g of serverGroups) {
      next[g.key] = nextCollapsed
    }
    setCollapsedGroups(next)
  }

  const modeLabel =
    state.config.proxy_mode === 'SystemProxy'
      ? 'System Proxy'
      : state.config.proxy_mode === 'Tun'
        ? 'TUN Mode'
        : 'Local Proxy'

  const handleConnectToggle = async () => {
    if (connecting) return
    if (state.running) {
      try {
        const next = await invoke<BackendState>('disconnect')
        setState(next)
        toast('Disconnected')
      } catch (err) {
        toast.error(String(err))
      }
      return
    }
    if (state.config.selected_index === null) {
      toast.warning('Select a server first')
      return
    }
    setConnecting(true)
    try {
      const next = await invoke<BackendState>('connect', { index: state.config.selected_index })
      setState(next)
      if (next.running) {
        toast.success('Connected', {
          description: next.real_ping_ms ? `${next.real_ping_ms} ms` : undefined,
        })
      } else {
        toast.error('Connection failed', {
          description: next.last_error?.slice(0, 90) || 'Check error details below.',
        })
      }
    } catch (err) {
      toast.error('Connection error', { description: String(err) })
    } finally {
      setConnecting(false)
    }
  }

  const handleImportSubmit = async (e?: React.FormEvent) => {
    e?.preventDefault()
    await importRawValue(importText)
  }

  const handleUpdateSubs = async () => {
    setMenuOpen(false)
    if (busy || state.config.subscriptions.length === 0) return
    setBusy(true)
    try {
      const res = await invoke<{ state: BackendState; updated: number }>('update_subs')
      setState(res.state)
      toast.success(`Updated ${res.updated} subscription(s)`)
    } catch (err) {
      toast.error('Update failed', { description: String(err) })
    } finally {
      setBusy(false)
    }
  }

  const handlePingAll = async () => {
    setMenuOpen(false)
    if (pinging || state.config.profiles.length === 0) return
    setPinging(true)
    try {
      const next = await invoke<BackendState>('ping_all')
      setState(next)
      toast.info('Ping test complete')
    } catch (err) {
      void syncState()
      toast.warning(String(err))
    } finally {
      setPinging(false)
    }
  }

  const handleSortPing = async () => {
    setMenuOpen(false)
    const next = await invoke<BackendState>('sort_by_ping')
    setState(next)
    toast('Sorted by lowest ping')
  }

  const handleCopySelectedUri = async () => {
    setMenuOpen(false)
    if (!selected) {
      toast.warning('No server selected')
      return
    }
    await navigator.clipboard.writeText(selected.uri)
    toast.success('Config link copied')
  }

  const handleSelectServer = async (index: number) => {
    const next = await invoke<BackendState>('select_server', { index })
    setState(next)
  }

  const handleDoubleClickServer = async (index: number) => {
    if (connecting) return
    setConnecting(true)
    try {
      const next = await invoke<BackendState>('connect', { index })
      setState(next)
      if (next.running) {
        const p = next.config.profiles[index]
        toast.success('Connected', { description: p ? cleanName(p.name) : undefined })
      } else if (next.last_error) {
        toast.error('Connection failed')
      }
    } catch (err) {
      toast.error(String(err))
    } finally {
      setConnecting(false)
    }
  }

  const handleDeleteServer = async (index: number) => {
    const next = await invoke<BackendState>('delete_server', { index })
    setState(next)
  }

  const handleClearServers = async () => {
    setMenuOpen(false)
    const next = await invoke<BackendState>('clear_servers')
    setState(next)
    toast('Server list cleared')
  }

  const handleRemoveSub = async (url: string) => {
    const next = await invoke<BackendState>('remove_sub', { url })
    setState(next)
    toast('Subscription removed')
  }

  const handleThemeChange = async (nextTheme: string) => {
    const t = nextTheme as ThemeMode
    applyDomTheme(t)
    setState((prev) => ({
      ...prev,
      config: { ...prev.config, theme: t },
    }))
    try {
      const next = await invoke<BackendState>('set_theme', { theme: t })
      setState(next)
    } catch (err) {
      toast.error(String(err))
    }
  }

  const handleModeChange = async (nextMode: string) => {
    try {
      const next = await invoke<BackendState>('set_proxy_mode', { mode: nextMode })
      setState(next)
    } catch (err) {
      toast.error(String(err))
    }
  }

  const handleBypassChange = async (checked: boolean) => {
    try {
      const next = await invoke<BackendState>('set_bypass_iran', { bypass: checked })
      setState(next)
    } catch (err) {
      toast.error(String(err))
    }
  }

  const handleAddBypassRule = async (e?: React.FormEvent) => {
    e?.preventDefault()
    const raw = bypassInput.trim()
    if (!raw) return
    try {
      const next = await invoke<BackendState>('add_bypass_rule', { rule: raw })
      setState(next)
      setBypassInput('')
      toast.success('Direct rule added')
    } catch (err) {
      toast.error(String(err))
    }
  }

  const handleRemoveBypassRule = async (rule: string) => {
    try {
      const next = await invoke<BackendState>('remove_bypass_rule', { rule })
      setState(next)
    } catch (err) {
      toast.error(String(err))
    }
  }

  const handleDismissError = async () => {
    const next = await invoke<BackendState>('clear_error')
    setState(next)
  }

  const handleCopyError = async () => {
    if (!state.last_error) return
    await navigator.clipboard.writeText(state.last_error)
    toast.success('Error copied')
  }

  const handleCopyLogs = async () => {
    await navigator.clipboard.writeText(state.logs.join('\n'))
    toast.success('Logs copied')
  }

  const handleClearLogs = async () => {
    const next = await invoke<BackendState>('clear_logs')
    setState(next)
  }

  // Clean monochrome neutral surfaces (zero blur, zero shaders)
  const bgPage =
    theme === 'PitchBlack'
      ? 'bg-[#09090b] text-neutral-100'
      : theme === 'Dark'
        ? 'bg-[#141416] text-neutral-100'
        : 'bg-[#f6f6f7] text-neutral-900'

  const headerCls =
    theme === 'PitchBlack'
      ? 'bg-[#0e0e11] border-white/[0.08]'
      : theme === 'Dark'
        ? 'bg-[#18181b] border-white/[0.08]'
        : 'bg-white border-neutral-200/90'

  const cardCls =
    theme === 'PitchBlack'
      ? 'bg-[#111114] border-white/[0.08]'
      : theme === 'Dark'
        ? 'bg-[#1b1b1f] border-white/[0.08]'
        : 'bg-white border-neutral-200/90 shadow-xs'

  const subBoxCls =
    theme === 'PitchBlack'
      ? 'bg-white/[0.03] border-white/[0.07]'
      : theme === 'Dark'
        ? 'bg-white/[0.035] border-white/[0.07]'
        : 'bg-neutral-50 border-neutral-200/80'

  const popoverCls =
    theme === 'PitchBlack'
      ? 'bg-[#121216] border-white/[0.12] text-neutral-100 shadow-xl'
      : theme === 'Dark'
        ? 'bg-[#1d1d22] border-white/[0.12] text-neutral-100 shadow-xl'
        : 'bg-white border-neutral-200 text-neutral-900 shadow-lg'

  const borderCls = isDark ? 'border-white/[0.08]' : 'border-neutral-200/85'
  const mutedText = isDark ? 'text-neutral-400' : 'text-neutral-500'
  const menuItemCls = isDark
    ? 'hover:bg-white/[0.07] text-neutral-100'
    : 'hover:bg-neutral-100 text-neutral-800'

  const powerBtnCls = connecting
    ? 'border-amber-500/60 bg-amber-500/15 text-amber-500'
    : state.running
      ? 'border-emerald-600 bg-emerald-600 text-white hover:bg-emerald-500'
      : state.last_error
        ? 'border-rose-500/60 bg-rose-500/15 text-rose-500'
        : isDark
          ? 'border-white/15 bg-white/[0.05] text-neutral-100 hover:bg-white/[0.1]'
          : 'border-neutral-300 bg-neutral-50 text-neutral-800 hover:bg-neutral-100'

  return (
    <div className={`grid h-dvh grid-rows-[auto_minmax(0,1fr)] overflow-hidden ${bgPage}`}>
      {/* Clean Neutral Top Header */}
      <header className={`relative z-30 shrink-0 border-b px-3 py-2 sm:px-5 ${headerCls}`}>
        <div className="mx-auto flex h-9 w-full max-w-[980px] items-center justify-between gap-2">
          <div className="flex min-w-0 items-center gap-2">
            <span
              className={`size-2 shrink-0 rounded-full ${
                connecting
                  ? 'bg-amber-400'
                  : state.running
                    ? 'bg-emerald-500'
                    : state.last_error
                      ? 'bg-rose-500'
                      : 'bg-neutral-400 dark:bg-neutral-600'
              }`}
            />
            <img src="/logo.svg" alt="" className="size-5 shrink-0" draggable={false} />
            <span className="truncate text-sm font-semibold tracking-tight">Carbon</span>
            <span className={`hidden font-mono text-[11px] sm:inline ${mutedText}`}>0.9.23</span>
          </div>

          <div className="flex shrink-0 items-center gap-1.5">
            <SegmentedControl
              aria-label="Navigation"
              value={view}
              onValueChange={(v) => {
                setView(v as 'home' | 'settings')
                mainScrollRef.current?.scrollTo({ top: 0 })
              }}
              options={[
                { value: 'home', label: 'Home', icon: <HomeIcon /> },
                { value: 'settings', label: 'Settings', icon: <SlidersIcon /> },
              ]}
            />

            <div ref={menuRef} className="relative shrink-0">
              <Button
                size="sm"
                aria-label="More actions"
                aria-expanded={menuOpen}
                onClick={() => setMenuOpen((o) => !o)}
                className="w-8 px-0"
              >
                <MoreVerticalIcon className="size-4" />
              </Button>

              {menuOpen && (
                <div
                  role="menu"
                  className={`absolute top-10 right-0 z-50 w-56 rounded-xl border p-1.5 ${popoverCls}`}
                >
                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => void handlePasteFromClipboard()}
                    className={`flex w-full cursor-pointer items-center justify-between rounded-lg px-2.5 py-1.5 text-left text-xs font-medium ${menuItemCls}`}
                  >
                    <span className="flex items-center gap-2">
                      <ClipboardIcon className="size-3.5 opacity-75" />
                      Paste &amp; Import
                    </span>
                    <span className={`font-mono text-[10px] ${mutedText}`}>Ctrl+V</span>
                  </button>

                  <button
                    type="button"
                    role="menuitem"
                    onClick={() => {
                      setMenuOpen(false)
                      setQrOpen(true)
                    }}
                    className={`flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium ${menuItemCls}`}
                  >
                    <QrCodeIcon className="size-3.5 opacity-75" />
                    Scan QR Code
                  </button>

                  <div className={`my-1 border-t ${borderCls}`} />

                  <button
                    type="button"
                    role="menuitem"
                    disabled={busy || state.config.subscriptions.length === 0}
                    onClick={() => void handleUpdateSubs()}
                    className={`flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium disabled:cursor-not-allowed disabled:opacity-40 ${menuItemCls}`}
                  >
                    <RefreshIcon className="size-3.5 opacity-75" />
                    Update Subscriptions
                  </button>

                  <button
                    type="button"
                    role="menuitem"
                    disabled={pinging || state.config.profiles.length === 0}
                    onClick={() => void handlePingAll()}
                    className={`flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium disabled:cursor-not-allowed disabled:opacity-40 ${menuItemCls}`}
                  >
                    <ZapIcon className="size-3.5 opacity-75" />
                    Ping All Servers
                  </button>

                  <button
                    type="button"
                    role="menuitem"
                    disabled={state.config.profiles.length < 2}
                    onClick={() => void handleSortPing()}
                    className={`flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium disabled:cursor-not-allowed disabled:opacity-40 ${menuItemCls}`}
                  >
                    <ArrowDownIcon className="size-3.5 opacity-75" />
                    Sort by Lowest Ping
                  </button>

                  <button
                    type="button"
                    role="menuitem"
                    disabled={!selected}
                    onClick={() => void handleCopySelectedUri()}
                    className={`flex w-full cursor-pointer items-center gap-2 rounded-lg px-2.5 py-1.5 text-left text-xs font-medium disabled:cursor-not-allowed disabled:opacity-40 ${menuItemCls}`}
                  >
                    <CopyIcon className="size-3.5 opacity-75" />
                    Copy Selected Config
                  </button>
                </div>
              )}
            </div>
          </div>
        </div>
      </header>

      {/* Main Workspace */}
      <div
        ref={mainScrollRef}
        className="min-h-0 overflow-x-hidden overflow-y-auto px-3 py-3 sm:px-5 sm:py-4"
      >
        {view === 'home' ? (
          <div className="mx-auto grid w-full max-w-[560px] grid-cols-1 gap-3 pb-4 md:h-full md:max-w-[980px] md:grid-cols-[325px_minmax(0,1fr)] md:gap-4 md:pb-0">
            {/* Left Column */}
            <div className="flex flex-col gap-3 overflow-x-hidden md:sticky md:top-0 md:max-h-[calc(100dvh-5rem)] md:overflow-y-auto">
              {/* Connect Card */}
              <section className={`flex flex-col items-center gap-3 rounded-xl border p-4 ${cardCls}`}>
                <button
                  type="button"
                  aria-label={state.running ? 'Disconnect' : 'Connect'}
                  disabled={connecting || (!state.running && !selected)}
                  onClick={handleConnectToggle}
                  className={`flex size-20 cursor-pointer items-center justify-center rounded-full border-2 transition-colors active:scale-[0.97] disabled:cursor-not-allowed disabled:opacity-40 ${powerBtnCls}`}
                >
                  <PowerIcon className="size-8" />
                </button>

                <div className="flex flex-col items-center gap-0.5 text-center">
                  <p
                    className={`text-sm font-semibold ${
                      connecting
                        ? 'text-amber-500'
                        : state.running
                          ? 'text-emerald-600 dark:text-emerald-400'
                          : ''
                    }`}
                  >
                    {connecting ? 'Connecting...' : state.running ? 'Connected' : 'Disconnected'}
                  </p>
                  {state.running && state.connected_secs !== null ? (
                    <p className={`font-mono text-xs tabular-nums ${mutedText}`}>
                      <UptimeText
                        running={state.running}
                        baseSecs={state.connected_secs}
                        pingMs={state.real_ping_ms}
                      />
                    </p>
                  ) : (
                    <p className={`text-xs ${mutedText}`}>
                      {selected ? 'Click to connect' : 'Paste a link or scan QR'}
                    </p>
                  )}
                </div>

                <div className={`flex w-full items-center gap-2.5 rounded-lg border px-2.5 py-2 ${subBoxCls}`}>
                  {selected ? (
                    <>
                      <FlagIcon code={selected.country} className="size-6" />
                      <div className="min-w-0 flex-1">
                        <p className="truncate text-xs font-semibold">{cleanName(selected.name)}</p>
                        <p className={`truncate text-[11px] tabular-nums ${mutedText}`}>
                          {modeLabel} · {selected.protocol}
                          {selected.security && selected.security !== 'NONE'
                            ? ` · ${selected.security}`
                            : ''}
                        </p>
                      </div>
                    </>
                  ) : (
                    <p className={`w-full text-center text-xs ${mutedText}`}>No server selected</p>
                  )}
                </div>
              </section>

              {/* Error Diagnostics */}
              {state.last_error && (
                <section
                  role="alert"
                  className={`flex flex-col gap-2 rounded-xl border border-rose-500/35 p-3 ${
                    isDark ? 'bg-rose-950/25' : 'bg-rose-50'
                  }`}
                >
                  <div className="flex items-center justify-between gap-2">
                    <span className="flex items-center gap-1.5 text-xs font-semibold text-rose-500">
                      <AlertIcon className="size-3.5 shrink-0" />
                      Connection Error
                    </span>
                    <button
                      type="button"
                      aria-label="Dismiss error"
                      onClick={() => void handleDismissError()}
                      className="cursor-pointer rounded p-0.5 text-rose-400 hover:text-rose-500"
                    >
                      <CancelIcon className="size-3.5" />
                    </button>
                  </div>

                  {state.error_hint && (
                    <p
                      dir="rtl"
                      className={`text-right text-xs leading-relaxed ${
                        isDark ? 'text-rose-100' : 'text-rose-900'
                      }`}
                    >
                      {state.error_hint}
                    </p>
                  )}

                  <div
                    className={`max-h-24 overflow-y-auto rounded-lg border border-rose-500/20 px-2.5 py-1.5 font-mono text-[11px] whitespace-pre-wrap break-all select-text ${
                      isDark ? 'bg-black/40 text-rose-300' : 'bg-white text-rose-700'
                    }`}
                  >
                    {state.last_error}
                  </div>

                  <div className="flex items-center justify-end gap-3">
                    <button
                      type="button"
                      onClick={() => void handleCopyError()}
                      className="cursor-pointer text-[11px] font-medium text-rose-500 hover:underline"
                    >
                      Copy Error
                    </button>
                    <button
                      type="button"
                      onClick={() => setView('settings')}
                      className="cursor-pointer text-[11px] font-medium text-rose-500 hover:underline"
                    >
                      Core Logs
                    </button>
                  </div>
                </section>
              )}

              {/* Import Bar */}
              <form onSubmit={handleImportSubmit} className="flex items-center gap-1.5">
                <TextInput
                  aria-label="Config or subscription link"
                  placeholder="Paste link or press Ctrl+V..."
                  value={importText}
                  onValueChange={setImportText}
                  start={<LinkIcon />}
                  className="min-w-0 flex-1"
                />
                {importText.trim() ? (
                  <Button type="submit" variant="primary" disabled={busy}>
                    Import
                  </Button>
                ) : (
                  <>
                    <Button
                      aria-label="Paste from clipboard"
                      title="Paste"
                      disabled={busy}
                      onClick={() => void handlePasteFromClipboard()}
                      className="w-9 px-0"
                    >
                      <ClipboardIcon className="size-4" />
                    </Button>
                    <Button
                      aria-label="Scan QR Code"
                      title="Scan QR"
                      disabled={busy}
                      onClick={() => setQrOpen(true)}
                      className="w-9 px-0"
                    >
                      <QrCodeIcon className="size-4" />
                    </Button>
                  </>
                )}
              </form>

              {/* Live Traffic & Quick Routing */}
              <LiveTrafficCard
                running={state.running}
                proxyMode={state.config.proxy_mode}
                bypassIran={state.config.bypass_iran}
                cardCls={cardCls}
                subBoxCls={subBoxCls}
                borderCls={borderCls}
                mutedText={mutedText}
                onModeChange={(m) => void handleModeChange(m)}
                onBypassChange={(c) => void handleBypassChange(c)}
              />

              <div
                className={`hidden items-center justify-between gap-2 px-1 text-[11px] md:mt-auto md:flex ${mutedText}`}
              >
                <span className="min-w-0 truncate">{cleanName(state.status)}</span>
                <span className="shrink-0 font-mono tabular-nums">
                  127.0.0.1:{state.config.local_port}
                </span>
              </div>
            </div>

            {/* Right Column: Server List */}
            <div className="flex min-h-0 flex-col gap-2.5">
              <div className="flex shrink-0 items-center justify-between gap-2">
                <div className="flex min-w-0 items-center gap-2">
                  <span className={`truncate text-xs font-medium ${mutedText}`}>
                    {serverGroups.length > 1
                      ? `${serverGroups.length} Subs · ${totalRealServers} Servers`
                      : `Servers (${totalRealServers})`}
                  </span>
                  {serverGroups.length > 1 && (
                    <Button size="sm" variant="ghost" onClick={toggleAllGroups} className="h-7 px-2 text-[11px]">
                      {allGroupsOpen ? 'Collapse' : 'Expand'}
                    </Button>
                  )}
                </div>

                <div className="flex shrink-0 items-center gap-1">
                  <Button
                    size="sm"
                    aria-label="Search servers"
                    title="Search"
                    disabled={state.config.profiles.length === 0}
                    onClick={() => {
                      setSearchOpen((prev) => {
                        if (prev) setSearchQuery('')
                        return !prev
                      })
                    }}
                    className="w-8 px-0"
                  >
                    <SearchIcon className="size-3.5" />
                  </Button>
                  <Button
                    size="sm"
                    aria-label="Ping all servers"
                    title="Ping All"
                    disabled={pinging || state.config.profiles.length === 0}
                    onClick={() => void handlePingAll()}
                    className="w-8 px-0"
                  >
                    <ZapIcon className="size-3.5" />
                  </Button>
                  {state.config.subscriptions.length > 0 && (
                    <Button
                      size="sm"
                      aria-label="Update subscriptions"
                      title="Update Subscriptions"
                      disabled={busy}
                      onClick={() => void handleUpdateSubs()}
                      className="w-8 px-0"
                    >
                      <RefreshIcon className="size-3.5" />
                    </Button>
                  )}
                  <Button
                    size="sm"
                    aria-label="Sort by ping"
                    title="Sort by Ping"
                    disabled={state.config.profiles.length < 2}
                    onClick={() => void handleSortPing()}
                    className="w-8 px-0"
                  >
                    <ArrowDownIcon className="size-3.5" />
                  </Button>
                </div>
              </div>

              {searchOpen && (
                <TextInput
                  size="sm"
                  aria-label="Filter servers"
                  placeholder="Filter by country, name, or protocol..."
                  value={searchQuery}
                  onValueChange={setSearchQuery}
                  start={<SearchIcon />}
                />
              )}

              <div className="flex flex-col gap-2.5 pb-2 md:min-h-0 md:flex-1 md:overflow-y-auto md:pr-0.5">
                {serverGroups.length === 0 ? (
                  <section
                    className={`flex min-h-36 flex-col items-center justify-center gap-1.5 rounded-xl border px-4 text-center text-xs ${cardCls} ${mutedText}`}
                  >
                    {normalizedQuery ? (
                      <p>No servers matching &ldquo;{searchQuery}&rdquo;.</p>
                    ) : (
                      <>
                        <p className="font-medium">No servers yet</p>
                        <p className="text-[11px]">
                          Press <span className="font-mono font-semibold">Ctrl+V</span>, click Paste,
                          or scan a QR code to add servers.
                        </p>
                      </>
                    )}
                  </section>
                ) : (
                  serverGroups.map((group) => {
                    const open = isGroupOpen(group.key)
                    const hasSelected = group.items.some(
                      (it) => it.index === state.config.selected_index,
                    )
                    const info = group.info
                    const used = info ? info.upload + info.download : 0
                    const hasQuota = Boolean(info && info.total > 0)
                    const frac = hasQuota && info ? Math.min(1, used / info.total) : 0
                    const exp = info ? formatExpire(info.expire) : null

                    return (
                      <div key={group.key} className={`overflow-hidden rounded-xl border ${cardCls}`}>
                        <div
                          role="button"
                          tabIndex={0}
                          aria-expanded={open}
                          onClick={() => toggleGroup(group.key)}
                          onKeyDown={(e) => {
                            if (e.key === 'Enter' || e.key === ' ') {
                              e.preventDefault()
                              toggleGroup(group.key)
                            }
                          }}
                          className={`flex w-full cursor-pointer flex-col gap-1.5 px-3 py-2.5 text-left transition-colors ${
                            isDark ? 'hover:bg-white/[0.03]' : 'hover:bg-neutral-50'
                          }`}
                        >
                          <div className="flex w-full items-center justify-between gap-2">
                            <div className="flex min-w-0 flex-1 items-center gap-2">
                              <ChevronDownIcon
                                className={`size-3.5 shrink-0 transition-transform ${mutedText} ${
                                  open ? 'rotate-0' : '-rotate-90'
                                }`}
                              />
                              <span className="truncate text-xs font-semibold">{group.title}</span>
                              {hasSelected && (
                                <span
                                  className={`size-1.5 shrink-0 rounded-full ${
                                    state.running ? 'bg-emerald-500' : 'bg-neutral-400'
                                  }`}
                                />
                              )}
                            </div>

                            <div className="flex shrink-0 items-center gap-1.5">
                              {group.bestPing !== null && (
                                <span
                                  className={`font-mono text-[11px] tabular-nums ${pingColorCls(group.bestPing)}`}
                                >
                                  {group.bestPing} ms
                                </span>
                              )}
                              {exp && (
                                <span className="rounded bg-amber-500/12 px-1.5 py-0.5 text-[10px] font-medium text-amber-600 dark:text-amber-400">
                                  {exp}
                                </span>
                              )}
                              <span
                                className={`rounded px-1.5 py-0.5 font-mono text-[10px] font-medium tabular-nums ${
                                  isDark
                                    ? 'bg-white/[0.07] text-neutral-300'
                                    : 'bg-neutral-100 text-neutral-600'
                                }`}
                              >
                                {group.items.length}
                              </span>
                            </div>
                          </div>

                          {hasQuota && info && (
                            <div className="flex w-full items-center gap-2 pl-5.5">
                              <div className="h-1 flex-1 overflow-hidden rounded-full bg-neutral-200 dark:bg-white/10">
                                <div
                                  className={`h-full rounded-full ${
                                    frac > 0.85
                                      ? 'bg-rose-500'
                                      : frac > 0.65
                                        ? 'bg-amber-500'
                                        : 'bg-neutral-700 dark:bg-neutral-300'
                                  }`}
                                  style={{ width: `${Math.max(3, frac * 100)}%` }}
                                />
                              </div>
                              <span className={`shrink-0 font-mono text-[10px] tabular-nums ${mutedText}`}>
                                {formatBytes(used)} / {formatBytes(info.total)}
                              </span>
                            </div>
                          )}
                        </div>

                        {open && (
                          <div className={`border-t ${borderCls}`}>
                            {group.infoNotices.length > 0 && (
                              <div
                                className={`flex flex-wrap items-center gap-x-2.5 gap-y-1 border-b px-3 py-1.5 text-[11px] ${borderCls} ${
                                  isDark ? 'bg-white/[0.02]' : 'bg-neutral-50/80'
                                } ${mutedText}`}
                              >
                                <InfoIcon className="size-3.5 shrink-0 opacity-75" />
                                {group.infoNotices.map((notice, ni) => (
                                  <span key={ni} className="truncate font-medium">
                                    {notice}
                                  </span>
                                ))}
                              </div>
                            )}

                            <ul className="flex flex-col gap-0.5 p-1">
                              {group.items.map(({ profile: p, index: idx }) => {
                                const isSel = state.config.selected_index === idx
                                return (
                                  <li
                                    key={`${p.uri}-${idx}`}
                                    onClick={() => void handleSelectServer(idx)}
                                    onDoubleClick={() => void handleDoubleClickServer(idx)}
                                    className={`group flex cursor-pointer items-center justify-between gap-2 rounded-lg px-2.5 py-2 transition-colors ${
                                      isSel
                                        ? isDark
                                          ? 'bg-white/[0.1] text-white'
                                          : 'bg-neutral-900/[0.06] text-neutral-950'
                                        : isDark
                                          ? 'hover:bg-white/[0.04]'
                                          : 'hover:bg-neutral-100/80'
                                    }`}
                                  >
                                    <div className="flex min-w-0 flex-1 items-center gap-2.5">
                                      <FlagIcon code={p.country} className="size-5" />
                                      <span className="truncate text-[13px] font-medium">
                                        {cleanName(p.name)}
                                      </span>
                                    </div>

                                    <div className="flex shrink-0 items-center gap-2">
                                      {p.ping_ms !== null && (
                                        <span
                                          className={`font-mono text-xs tabular-nums ${pingColorCls(p.ping_ms)}`}
                                        >
                                          {p.ping_ms} ms
                                        </span>
                                      )}
                                      <span className={`hidden text-[11px] sm:inline ${mutedText}`}>
                                        {p.protocol}
                                      </span>
                                      <button
                                        type="button"
                                        aria-label="Remove server"
                                        onClick={(e) => {
                                          e.stopPropagation()
                                          void handleDeleteServer(idx)
                                        }}
                                        className={`cursor-pointer rounded p-0.5 opacity-0 transition-opacity group-hover:opacity-75 focus:opacity-100 hover:!opacity-100 ${mutedText}`}
                                      >
                                        <CancelIcon className="size-3.5" />
                                      </button>
                                    </div>
                                  </li>
                                )
                              })}
                            </ul>
                          </div>
                        )}
                      </div>
                    )
                  })
                )}
              </div>

              <footer
                className={`flex shrink-0 items-center justify-between gap-2 px-1 text-[11px] md:hidden ${mutedText}`}
              >
                <span className="min-w-0 truncate">{cleanName(state.status)}</span>
                <span className="shrink-0 font-mono tabular-nums">
                  127.0.0.1:{state.config.local_port}
                </span>
              </footer>
            </div>
          </div>
        ) : (
          <div className="mx-auto grid w-full max-w-[620px] grid-cols-1 gap-3 pb-4 md:max-w-[980px] md:grid-cols-2 md:items-start md:gap-4">
            <div className="flex flex-col gap-3">
              <section
                className={`flex flex-col gap-3 rounded-xl border p-4 sm:flex-row sm:items-center sm:justify-between ${cardCls}`}
              >
                <div className="min-w-0">
                  <p className="text-sm font-medium">Theme</p>
                  <p className={`text-xs ${mutedText}`}>Neutral Black, Dark, or Light</p>
                </div>
                <SegmentedControl
                  aria-label="Theme"
                  value={theme}
                  onValueChange={handleThemeChange}
                  options={[
                    { value: 'PitchBlack', label: 'Black' },
                    { value: 'Dark', label: 'Dark' },
                    { value: 'Light', label: 'Light' },
                  ]}
                />
              </section>

              <section className={`flex flex-col gap-4 rounded-xl border p-4 ${cardCls}`}>
                <div className="flex flex-col gap-2.5 sm:flex-row sm:items-center sm:justify-between">
                  <div className="min-w-0">
                    <p className="text-sm font-medium">Routing Mode</p>
                    <p className={`text-xs ${mutedText}`}>How Windows traffic enters the tunnel</p>
                  </div>
                  <SegmentedControl
                    aria-label="Routing mode"
                    value={state.config.proxy_mode}
                    onValueChange={handleModeChange}
                    options={[
                      { value: 'SystemProxy', label: 'System' },
                      { value: 'Tun', label: 'TUN' },
                      { value: 'LocalOnly', label: 'Local' },
                    ]}
                  />
                </div>

                <div className={`border-t pt-3.5 ${borderCls}`}>
                  <ToggleSwitch
                    label="Bypass .ir domains & local network"
                    description="Direct connection for Iranian sites and LAN IPs"
                    checked={state.config.bypass_iran}
                    onChange={handleBypassChange}
                  />
                </div>

                <div className={`flex flex-col gap-2.5 border-t pt-3.5 ${borderCls}`}>
                  <div>
                    <p className="text-sm font-medium">Direct Bypass (Domains &amp; IPs)</p>
                    <p className={`text-xs ${mutedText}`}>
                      Direct system internet without VPN (domains, IPs, CIDR)
                    </p>
                  </div>

                  <form onSubmit={handleAddBypassRule} className="flex items-center gap-2">
                    <TextInput
                      aria-label="Direct domain or IP"
                      placeholder="digikala.com, 185.143.232.0/22..."
                      value={bypassInput}
                      onValueChange={setBypassInput}
                      className="min-w-0 flex-1"
                    />
                    <Button type="submit" variant="primary" disabled={!bypassInput.trim()}>
                      Add
                    </Button>
                  </form>

                  {state.config.bypass_rules.length > 0 && (
                    <div className="flex flex-wrap gap-1.5">
                      {state.config.bypass_rules.map((rule) => (
                        <span
                          key={rule}
                          className={`inline-flex items-center gap-1.5 rounded-md border px-2 py-0.5 font-mono text-xs ${subBoxCls}`}
                        >
                          <span>{rule}</span>
                          <button
                            type="button"
                            aria-label={`Remove ${rule}`}
                            onClick={() => void handleRemoveBypassRule(rule)}
                            className={`cursor-pointer opacity-60 hover:opacity-100 ${mutedText}`}
                          >
                            <CancelIcon className="size-3" />
                          </button>
                        </span>
                      ))}
                    </div>
                  )}
                </div>
              </section>
            </div>

            <div className="flex flex-col gap-3">
              <section className={`flex flex-col gap-3 rounded-xl border p-4 ${cardCls}`}>
                <div className="flex items-center justify-between gap-2">
                  <p className="text-sm font-medium">
                    Subscriptions ({state.config.subscriptions.length})
                  </p>
                  <Button
                    size="sm"
                    variant="danger"
                    disabled={state.config.profiles.length === 0}
                    onClick={handleClearServers}
                    icon={<DeleteIcon className="size-3.5" />}
                  >
                    Clear Servers
                  </Button>
                </div>

                {state.config.subscriptions.length === 0 ? (
                  <p className={`text-xs ${mutedText}`}>No subscriptions saved yet.</p>
                ) : (
                  <div className="flex flex-col gap-2">
                    {state.config.subscriptions.map((url) => {
                      const info = state.config.sub_infos.find((s) => s.url === url)
                      const used = info ? info.upload + info.download : 0
                      const frac = info && info.total > 0 ? Math.min(1, used / info.total) : 0
                      const exp = info ? formatExpire(info.expire) : null
                      const count = state.config.profiles.filter(
                        (p) => p.sub_url === url && !isInfoProfile(p),
                      ).length

                      return (
                        <div key={url} className={`rounded-lg border p-3 ${subBoxCls}`}>
                          <div className="flex items-center justify-between gap-2">
                            <div className="min-w-0">
                              <p className="truncate text-xs font-semibold">
                                {subDisplayName(url, info)}
                                <span className={`ml-1.5 font-mono font-normal ${mutedText}`}>
                                  ({count})
                                </span>
                                {exp && (
                                  <span className="ml-1.5 font-normal text-amber-500">{exp}</span>
                                )}
                              </p>
                              <p className={`truncate text-[11px] ${mutedText}`}>{url}</p>
                            </div>
                            <button
                              type="button"
                              onClick={() => void handleRemoveSub(url)}
                              className="shrink-0 cursor-pointer text-xs font-medium text-rose-500 hover:underline"
                            >
                              Remove
                            </button>
                          </div>

                          {info && info.total > 0 && (
                            <div className="mt-2">
                              <div className="h-1 w-full overflow-hidden rounded-full bg-neutral-200 dark:bg-white/10">
                                <div
                                  className={`h-full rounded-full ${
                                    frac > 0.85
                                      ? 'bg-rose-500'
                                      : frac > 0.65
                                        ? 'bg-amber-500'
                                        : 'bg-neutral-700 dark:bg-neutral-300'
                                  }`}
                                  style={{ width: `${Math.max(3, frac * 100)}%` }}
                                />
                              </div>
                              <p className={`mt-1 text-[11px] tabular-nums ${mutedText}`}>
                                {formatBytes(used)} / {formatBytes(info.total)} (
                                {Math.round(frac * 100)}%)
                              </p>
                            </div>
                          )}
                        </div>
                      )
                    })}
                  </div>
                )}
              </section>

              <section className={`flex flex-col gap-2.5 rounded-xl border p-4 ${cardCls}`}>
                <div className="flex items-center justify-between gap-2">
                  <p className="text-sm font-medium">Core Logs</p>
                  <div className="flex items-center gap-1">
                    <Button
                      size="sm"
                      disabled={state.logs.length === 0}
                      onClick={handleCopyLogs}
                      icon={<CopyIcon className="size-3.5" />}
                    >
                      Copy
                    </Button>
                    <Button
                      size="sm"
                      disabled={state.logs.length === 0}
                      onClick={handleClearLogs}
                      icon={<DeleteIcon className="size-3.5" />}
                    >
                      Clear
                    </Button>
                  </div>
                </div>

                <div
                  className={`max-h-56 overflow-y-auto rounded-lg border p-2.5 font-mono text-[11px] leading-relaxed select-text md:max-h-72 ${borderCls} ${
                    isDark ? 'bg-black/35' : 'bg-neutral-100/80'
                  }`}
                >
                  {state.logs.length === 0 ? (
                    <span className={mutedText}>No core logs yet.</span>
                  ) : (
                    state.logs.map((line, i) => {
                      const cls =
                        line.includes('FATAL') || line.includes('ERROR')
                          ? 'text-rose-500'
                          : line.includes('WARN')
                            ? 'text-amber-500'
                            : ''
                      return (
                        <div key={i} className={`break-all ${cls}`}>
                          {line}
                        </div>
                      )
                    })
                  )}
                </div>
              </section>
            </div>
          </div>
        )}
      </div>

      {qrOpen && (
        <Suspense fallback={null}>
          <QrScannerModal
            open={qrOpen}
            isDark={isDark}
            themeKey={theme}
            onClose={() => setQrOpen(false)}
            onDetected={(val) => void importRawValue(val, 'QR')}
          />
        </Suspense>
      )}

      <ToastHost />
    </div>
  )
}
