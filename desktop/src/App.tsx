import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { lazy, Suspense, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react'

import {
  GlassButton,
  GlassButtonGroup,
  GlassButtonGroupItem,
  GlassButtonGroupSeparator,
  GlassTabs,
} from '@/components/liquid-glass'
import { Switch } from '@/components/liquid-glass/controls/Switch'
import { GlassInput } from '@/components/liquid-glass/glass-input'
import { GlassSurfaceProvider } from '@/components/liquid-glass/glass-surface'
import { GlassToaster, toast } from '@/components/liquid-glass/glass-toast'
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
  MinusIcon,
  SquareIcon,
  ZapIcon,
} from '@/Icons'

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
  const bg = mode === 'PitchBlack' ? '#070709' : mode === 'Dark' ? '#16171b' : '#f4f5f7'

  root.classList.toggle('dark', isDark)
  root.classList.toggle('pitch-black', mode === 'PitchBlack')
  root.style.colorScheme = isDark ? 'dark' : 'light'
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
      ? 'text-amber-500 dark:text-amber-400'
      : 'text-rose-500 dark:text-rose-400'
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
  isDark,
  theme,
  proxyMode,
  bypassIran,
  panelCls,
  subtleBorder,
  mutedText,
  onModeChange,
  onBypassChange,
}: {
  running: boolean
  isDark: boolean
  theme: ThemeMode
  proxyMode: ProxyMode
  bypassIran: boolean
  panelCls: string
  subtleBorder: string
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

  const statBoxCls = isDark
    ? 'bg-white/[0.04] border-white/[0.08]'
    : 'bg-black/[0.025] border-black/[0.06]'

  return (
    <section className={`flex flex-col gap-3 squircle squircle-card border p-3.5 ${panelCls}`}>
      {/* Live Download / Upload Speed */}
      <div className="grid grid-cols-2 gap-2">
        <div className={`flex flex-col gap-0.5 squircle squircle-inner border px-3 py-2 ${statBoxCls}`}>
          <span className={`flex items-center gap-1 text-[10px] font-medium uppercase tracking-wider ${mutedText}`}>
            <ArrowDownIcon className="size-3 text-emerald-500" />
            Download
          </span>
          <span className="font-mono text-sm font-semibold tabular-nums">
            {running ? formatSpeed(traffic.down_bps) : '0 B/s'}
          </span>
          <span className={`font-mono text-[10px] tabular-nums ${mutedText}`}>
            {formatBytes(traffic.session_down)}
          </span>
        </div>

        <div className={`flex flex-col gap-0.5 squircle squircle-inner border px-3 py-2 ${statBoxCls}`}>
          <span className={`flex items-center gap-1 text-[10px] font-medium uppercase tracking-wider ${mutedText}`}>
            <ArrowUpIcon className="size-3 text-sky-500" />
            Upload
          </span>
          <span className="font-mono text-sm font-semibold tabular-nums">
            {running ? formatSpeed(traffic.up_bps) : '0 B/s'}
          </span>
          <span className={`font-mono text-[10px] tabular-nums ${mutedText}`}>
            {formatBytes(traffic.session_up)}
          </span>
        </div>
      </div>

      {/* Quick Routing Mode + Direct .ir Bypass */}
      <div className={`flex flex-col gap-2.5 border-t pt-3 ${subtleBorder}`}>
        <div className="flex items-center justify-between gap-2">
          <span className={`text-xs font-medium ${mutedText}`}>Routing</span>
          <GlassTabs
            key={`quick-mode-${theme}`}
            aria-label="Quick routing mode"
            size="sm"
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
            className={`cursor-pointer rounded-full px-2.5 py-0.5 text-[11px] font-medium transition-colors ${
              bypassIran
                ? 'bg-emerald-500/15 text-emerald-600 ring-1 ring-emerald-500/35 dark:text-emerald-400'
                : isDark
                  ? 'bg-white/[0.06] text-neutral-400 hover:bg-white/[0.1]'
                  : 'bg-black/[0.05] text-neutral-500 hover:bg-black/[0.08]'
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
  const [isMaximized, setIsMaximized] = useState(false)
  const [scrolledDown, setScrolledDown] = useState(false)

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
    let unlisten: (() => void) | null = null
    void listen('state-changed', () => {
      void syncState()
    }).then((fn) => {
      unlisten = fn
    })
    return () => {
      if (unlisten) unlisten()
    }
  }, [syncState])

  const handleHeaderMouseDown = (e: React.MouseEvent<HTMLElement>) => {
    if (e.button !== 0) return
    const target = e.target as HTMLElement | null
    if (target?.closest('button, input, a, [role="menu"], [role="tab"]')) return
    void invoke('win_start_drag')
  }

  const handleToggleMaximize = async () => {
    try {
      const next = await invoke<boolean>('win_toggle_maximize')
      setIsMaximized(next)
    } catch {}
  }

  const handleHeaderDoubleClick = (e: React.MouseEvent<HTMLElement>) => {
    const target = e.target as HTMLElement | null
    if (target?.closest('button, input, a, [role="menu"], [role="tab"]')) return
    void handleToggleMaximize()
  }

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
    let raf2 = 0
    const raf1 = requestAnimationFrame(() => {
      raf2 = requestAnimationFrame(() => {
        window.dispatchEvent(new Event('resize'))
      })
    })
    return () => {
      cancelAnimationFrame(raf1)
      cancelAnimationFrame(raf2)
    }
  }, [theme])

  useEffect(() => {
    let raf2 = 0
    const raf1 = requestAnimationFrame(() => {
      raf2 = requestAnimationFrame(() => {
        window.dispatchEvent(new Event('resize'))
      })
    })
    return () => {
      cancelAnimationFrame(raf1)
      cancelAnimationFrame(raf2)
    }
  }, [view, state.last_error])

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
    if (connecting) return
    const switchingWhileConnected = state.running && state.config.selected_index !== index
    if (switchingWhileConnected) setConnecting(true)
    try {
      const next = await invoke<BackendState>('select_server', { index })
      setState(next)
      if (switchingWhileConnected) {
        const p = next.config.profiles[index]
        if (next.running) {
          toast.success('Switched server', {
            description: p
              ? `${cleanName(p.name)}${next.real_ping_ms ? ` · ${next.real_ping_ms} ms` : ''}`
              : undefined,
          })
        } else if (next.last_error) {
          toast.error('Switch failed', { description: next.last_error.slice(0, 90) })
        }
      }
    } catch (err) {
      toast.error(String(err))
    } finally {
      if (switchingWhileConnected) setConnecting(false)
    }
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

  const handleMainScroll = (e: React.UIEvent<HTMLDivElement>) => {
    const y = e.currentTarget.scrollTop
    const next = y > 275
    if (next !== scrolledDown) {
      setScrolledDown(next)
    }
  }

  const scrollToTop = () => {
    mainScrollRef.current?.scrollTo({ top: 0, behavior: 'smooth' })
  }

  const bgPage =
    theme === 'PitchBlack'
      ? 'bg-[#070709] text-neutral-100'
      : theme === 'Dark'
        ? 'bg-[#16171b] text-neutral-100'
        : 'bg-[#f4f5f7] text-neutral-900'

  const headerBg =
    theme === 'PitchBlack'
      ? 'bg-[#0c0c10]/80 backdrop-blur-2xl'
      : theme === 'Dark'
        ? 'bg-[#1b1d23]/80 backdrop-blur-2xl'
        : 'bg-white/80 backdrop-blur-2xl'

  const panelCls =
    theme === 'PitchBlack'
      ? 'bg-[#111116]/75 border-white/[0.09] backdrop-blur-2xl backdrop-saturate-150 shadow-[inset_0_1px_0_rgba(255,255,255,0.06)]'
      : theme === 'Dark'
        ? 'bg-[#1e2028]/75 border-white/[0.1] backdrop-blur-2xl backdrop-saturate-150 shadow-[inset_0_1px_0_rgba(255,255,255,0.07)]'
        : 'bg-white/75 border-black/[0.08] backdrop-blur-2xl backdrop-saturate-150 shadow-[0_2px_12px_rgba(0,0,0,0.04),inset_0_1px_0_rgba(255,255,255,0.9)]'

  const glassSummaryCardCls =
    theme === 'PitchBlack'
      ? 'bg-gradient-to-b from-white/[0.06] to-white/[0.02] border-white/[0.11] backdrop-blur-2xl backdrop-saturate-150 shadow-[inset_0_1px_0_rgba(255,255,255,0.12),0_4px_16px_rgba(0,0,0,0.35)]'
      : theme === 'Dark'
        ? 'bg-gradient-to-b from-white/[0.08] to-white/[0.025] border-white/[0.12] backdrop-blur-2xl backdrop-saturate-150 shadow-[inset_0_1px_0_rgba(255,255,255,0.14),0_4px_16px_rgba(0,0,0,0.22)]'
        : 'bg-gradient-to-b from-white/90 to-white/55 border-black/[0.09] backdrop-blur-2xl backdrop-saturate-150 shadow-[inset_0_1px_0_rgba(255,255,255,0.95),0_4px_14px_rgba(0,0,0,0.05)]'

  const popoverCls =
    theme === 'PitchBlack'
      ? 'bg-[#101116]/76 border-white/[0.14] text-neutral-100 shadow-[0_20px_50px_rgba(0,0,0,0.65),inset_0_1px_0_rgba(255,255,255,0.18)]'
      : theme === 'Dark'
        ? 'bg-[#1b1d25]/78 border-white/[0.15] text-neutral-100 shadow-[0_20px_50px_rgba(0,0,0,0.45),inset_0_1px_0_rgba(255,255,255,0.2)]'
        : 'bg-white/74 border-black/[0.09] text-neutral-900 shadow-[0_18px_42px_rgba(0,0,0,0.12),inset_0_1px_0_rgba(255,255,255,0.98)]'

  const menuItemCls = isDark
    ? 'hover:bg-white/[0.09] active:bg-white/[0.13] text-neutral-100'
    : 'hover:bg-black/[0.05] active:bg-black/[0.08] text-neutral-800'

  const subtleBorder = isDark ? 'border-white/[0.08]' : 'border-black/[0.08]'
  const mutedText = isDark ? 'text-neutral-400' : 'text-neutral-500'

  const windowFrameCls = isMaximized
    ? 'rounded-none border-0'
    : `squircle squircle-window border ${isDark ? 'border-white/[0.14]' : 'border-black/[0.14]'}`

  const winCtrlCls = isDark
    ? 'text-neutral-400 hover:bg-white/[0.09] hover:text-neutral-100'
    : 'text-neutral-500 hover:bg-black/[0.06] hover:text-neutral-900'

  const orbMaterial = connecting || state.running || Boolean(state.last_error) ? 'tinted' : 'clear'
  const orbCls = connecting
    ? 'rounded-full outline-none bg-amber-400 text-neutral-950 shadow-[0_10px_26px_-6px_rgba(245,158,11,0.55)]'
    : state.running
      ? 'rounded-full outline-none bg-emerald-500 text-white shadow-[0_10px_28px_-6px_rgba(16,185,129,0.55)]'
      : state.last_error
        ? 'rounded-full outline-none bg-rose-500 text-white shadow-[0_10px_26px_-6px_rgba(244,63,94,0.5)]'
        : isDark
          ? 'rounded-full outline-none text-neutral-100 hover:text-emerald-300 shadow-[0_8px_22px_-6px_rgba(0,0,0,0.65)]'
          : 'rounded-full outline-none text-neutral-800 hover:text-emerald-600 shadow-[0_8px_22px_-6px_rgba(0,0,0,0.16)]'

  return (
    <GlassSurfaceProvider surface="hybrid">
      <div
        className={`relative isolate grid h-dvh grid-rows-[auto_minmax(0,1fr)] overflow-hidden ${bgPage} ${windowFrameCls}`}
      >
        {/* Lightweight CSS Grid Background */}
        <div
          aria-hidden
          className="pointer-events-none absolute inset-0 -z-10 opacity-45"
          style={{
            backgroundImage: isDark
              ? 'linear-gradient(to right, rgba(255,255,255,0.07) 1px, transparent 1px), linear-gradient(to bottom, rgba(255,255,255,0.07) 1px, transparent 1px)'
              : 'linear-gradient(to right, rgba(0,0,0,0.07) 1px, transparent 1px), linear-gradient(to bottom, rgba(0,0,0,0.07) 1px, transparent 1px)',
            backgroundSize: '48px 48px',
            backgroundPosition: 'center center',
            maskImage: 'radial-gradient(ellipse 65% 60% at 50% 50%, black 45%, transparent 100%)',
            WebkitMaskImage:
              'radial-gradient(ellipse 65% 60% at 50% 50%, black 45%, transparent 100%)',
          }}
        />

        {/* Symmetrical Frosted Glass Header aligned with workspace */}
        <header
          onMouseDown={handleHeaderMouseDown}
          onDoubleClick={handleHeaderDoubleClick}
          className={`relative z-30 shrink-0 border-b px-3 py-2 sm:px-4 ${headerBg} ${subtleBorder}`}
        >
          <div className="mx-auto flex min-h-10 w-full max-w-[1040px] items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-2">
              <span
                className={`size-2.5 shrink-0 rounded-full ${
                  connecting
                    ? 'animate-pulse bg-amber-400'
                    : state.running
                      ? 'bg-emerald-400 shadow-[0_0_10px_rgba(52,211,153,0.75)]'
                      : state.last_error
                        ? 'bg-rose-500'
                        : 'bg-neutral-500/60'
                }`}
              />
              <img src="/logo.svg" alt="" className="size-5 shrink-0 drop-shadow-[0_1px_2px_rgba(0,0,0,0.28)]" draggable={false} />
              <span className="truncate text-sm font-semibold tracking-tight">Carbon</span>
              <span className={`hidden text-xs sm:inline ${mutedText}`}>0.9.25</span>
            </div>

            <div className="flex shrink-0 items-center gap-1.5">
              <GlassTabs
                key={`nav-${theme}`}
                aria-label="Navigation"
                size="sm"
                value={view}
                onValueChange={(v) => {
                  setView(v as 'home' | 'settings')
                  setScrolledDown(false)
                  mainScrollRef.current?.scrollTo({ top: 0 })
                }}
                options={[
                  { value: 'home', label: 'Home', icon: <HomeIcon /> },
                  { value: 'settings', label: 'Settings', icon: <SlidersIcon /> },
                ]}
              />

              {/* 3-Dot Liquid Glass Menu */}
              <div ref={menuRef} className="relative shrink-0">
                <GlassButton
                  key={`more-btn-${theme}`}
                  size="sm"
                  material="clear"
                  pull={false}
                  aria-label="More actions"
                  aria-expanded={menuOpen}
                  onClick={() => setMenuOpen((o) => !o)}
                  style={{ width: 32, height: 32, borderRadius: 9999, padding: 0 }}
                  className="flex items-center justify-center"
                >
                  <MoreVerticalIcon className="size-4" />
                </GlassButton>

                {menuOpen && (
                  <div
                    role="menu"
                    className={`absolute top-11 right-0 z-50 w-64 overflow-hidden squircle squircle-modal border p-2 backdrop-blur-2xl backdrop-saturate-150 ${popoverCls}`}
                  >
                    <span
                      aria-hidden
                      className="pointer-events-none absolute inset-x-6 top-0 h-px bg-gradient-to-r from-transparent via-white/45 to-transparent"
                    />

                    <div className="flex flex-col gap-0.5">
                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => void handlePasteFromClipboard()}
                        className={`flex w-full cursor-pointer items-center justify-between gap-2 rounded-full px-2.5 py-1.5 text-left text-xs font-medium transition-colors ${menuItemCls}`}
                      >
                        <span className="flex items-center gap-2.5">
                          <span className="flex size-6 items-center justify-center rounded-full bg-emerald-500/15 text-emerald-500">
                            <ClipboardIcon className="size-3.5" />
                          </span>
                          Paste &amp; Import
                        </span>
                        <span
                          className={`rounded-full px-2 py-0.5 font-mono text-[10px] ${
                            isDark ? 'bg-white/[0.08] text-neutral-300' : 'bg-black/[0.05] text-neutral-600'
                          }`}
                        >
                          Ctrl+V
                        </span>
                      </button>

                      <button
                        type="button"
                        role="menuitem"
                        onClick={() => {
                          setMenuOpen(false)
                          setQrOpen(true)
                        }}
                        className={`flex w-full cursor-pointer items-center justify-between gap-2 rounded-full px-2.5 py-1.5 text-left text-xs font-medium transition-colors ${menuItemCls}`}
                      >
                        <span className="flex items-center gap-2.5">
                          <span className="flex size-6 items-center justify-center rounded-full bg-emerald-500/15 text-emerald-500">
                            <QrCodeIcon className="size-3.5" />
                          </span>
                          Scan QR Code
                        </span>
                        <span className={`text-[10px] ${mutedText}`}>Cam / Img</span>
                      </button>
                    </div>

                    <div className={`my-1.5 border-t ${subtleBorder}`} />

                    <div className="flex flex-col gap-0.5">
                      <button
                        type="button"
                        role="menuitem"
                        disabled={busy || state.config.subscriptions.length === 0}
                        onClick={() => void handleUpdateSubs()}
                        className={`flex w-full cursor-pointer items-center gap-2.5 rounded-full px-2.5 py-1.5 text-left text-xs font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-40 ${menuItemCls}`}
                      >
                        <span
                          className={`flex size-6 items-center justify-center rounded-full ${
                            isDark ? 'bg-white/[0.07]' : 'bg-black/[0.05]'
                          }`}
                        >
                          <RefreshIcon className="size-3.5 opacity-85" />
                        </span>
                        Update Subscriptions
                      </button>

                      <button
                        type="button"
                        role="menuitem"
                        disabled={pinging || state.config.profiles.length === 0}
                        onClick={() => void handlePingAll()}
                        className={`flex w-full cursor-pointer items-center gap-2.5 rounded-full px-2.5 py-1.5 text-left text-xs font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-40 ${menuItemCls}`}
                      >
                        <span
                          className={`flex size-6 items-center justify-center rounded-full ${
                            isDark ? 'bg-white/[0.07]' : 'bg-black/[0.05]'
                          }`}
                        >
                          <ZapIcon className="size-3.5 opacity-85" />
                        </span>
                        Ping All Servers
                      </button>

                      <button
                        type="button"
                        role="menuitem"
                        disabled={state.config.profiles.length < 2}
                        onClick={() => void handleSortPing()}
                        className={`flex w-full cursor-pointer items-center gap-2.5 rounded-full px-2.5 py-1.5 text-left text-xs font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-40 ${menuItemCls}`}
                      >
                        <span
                          className={`flex size-6 items-center justify-center rounded-full ${
                            isDark ? 'bg-white/[0.07]' : 'bg-black/[0.05]'
                          }`}
                        >
                          <ArrowDownIcon className="size-3.5 opacity-85" />
                        </span>
                        Sort by Lowest Ping
                      </button>

                      <button
                        type="button"
                        role="menuitem"
                        disabled={!selected}
                        onClick={() => void handleCopySelectedUri()}
                        className={`flex w-full cursor-pointer items-center gap-2.5 rounded-full px-2.5 py-1.5 text-left text-xs font-medium transition-colors disabled:cursor-not-allowed disabled:opacity-40 ${menuItemCls}`}
                      >
                        <span
                          className={`flex size-6 items-center justify-center rounded-full ${
                            isDark ? 'bg-white/[0.07]' : 'bg-black/[0.05]'
                          }`}
                        >
                          <CopyIcon className="size-3.5 opacity-85" />
                        </span>
                        Copy Selected Config
                      </button>
                    </div>

                    <div className={`my-1.5 border-t ${subtleBorder}`} />

                    <div className="flex flex-col items-center gap-1.5 px-1 pt-0.5 pb-1">
                      <span className={`self-start px-2 text-[10px] font-medium uppercase tracking-wider ${mutedText}`}>
                        Routing Mode
                      </span>
                      <GlassTabs
                        key={`menu-mode-${theme}`}
                        aria-label="Quick routing mode"
                        size="sm"
                        value={state.config.proxy_mode}
                        onValueChange={(v) => {
                          void handleModeChange(v)
                          setMenuOpen(false)
                        }}
                        options={[
                          { value: 'SystemProxy', label: 'System' },
                          { value: 'Tun', label: 'TUN' },
                          { value: 'LocalOnly', label: 'Local' },
                        ]}
                      />
                    </div>
                  </div>
                )}
              </div>
              <div className={`ml-1 flex items-center gap-0.5 border-l pl-1.5 ${subtleBorder}`}>
                <button
                  type="button"
                  aria-label="Minimize"
                  title="Minimize"
                  onClick={() => void invoke('win_minimize')}
                  className={`squircle squircle-sm flex size-7 cursor-pointer items-center justify-center transition-colors ${winCtrlCls}`}
                >
                  <MinusIcon className="size-3.5" />
                </button>
                <button
                  type="button"
                  aria-label="Maximize"
                  title="Maximize"
                  onClick={() => void handleToggleMaximize()}
                  className={`squircle squircle-sm flex size-7 cursor-pointer items-center justify-center transition-colors ${winCtrlCls}`}
                >
                  <SquareIcon className="size-3" />
                </button>
                <button
                  type="button"
                  aria-label="Close to tray"
                  title="Hide to System Tray"
                  onClick={() => void invoke('win_close')}
                  className="squircle squircle-sm flex size-7 cursor-pointer items-center justify-center text-neutral-400 transition-colors hover:bg-rose-500/15 hover:text-rose-500"
                >
                  <CancelIcon className="size-3.5" />
                </button>
              </div>
            </div>
          </div>
        </header>

        {/* Scrollable Workspace */}
        <div
          ref={mainScrollRef}
          onScroll={handleMainScroll}
          className="relative min-h-0 overflow-x-hidden overflow-y-auto scroll-smooth px-3 py-3 sm:px-5 sm:py-4"
        >
          {/* Floating Liquid Glass Mini-Bar on narrow screens */}
          {view === 'home' && (
            <div
              className={`sticky top-0 z-20 mx-auto max-w-[580px] transition-all duration-300 md:hidden ${
                scrolledDown
                  ? 'mb-3 translate-y-0 opacity-100'
                  : 'pointer-events-none -mb-14 -translate-y-4 opacity-0'
              }`}
            >
              <div
                className={`flex items-center justify-between gap-2.5 squircle squircle-card border px-3 py-2 backdrop-blur-2xl backdrop-saturate-150 ${popoverCls}`}
              >
                <div className="flex min-w-0 flex-1 items-center gap-2.5">
                  {selected ? (
                    <FlagIcon code={selected.country} className="size-7" />
                  ) : (
                    <span className="size-7 rounded-full bg-neutral-500/20" />
                  )}
                  <div className="min-w-0 flex-1">
                    <p className="truncate text-xs font-semibold">
                      {selected ? cleanName(selected.name) : 'No server'}
                    </p>
                    <p
                      className={`truncate font-mono text-[10px] tabular-nums ${
                        state.running ? 'text-emerald-500' : mutedText
                      }`}
                    >
                      {connecting ? (
                        'Connecting...'
                      ) : state.running && state.connected_secs !== null ? (
                        <UptimeText
                          running={state.running}
                          baseSecs={state.connected_secs}
                          pingMs={state.real_ping_ms}
                        />
                      ) : (
                        modeLabel
                      )}
                    </p>
                  </div>
                </div>

                <div className="flex shrink-0 items-center gap-1.5">
                  <GlassButton
                    key={`mini-orb-${theme}-${state.running}-${connecting}`}
                    size="sm"
                    material={orbMaterial}
                    pull={false}
                    aria-label={state.running ? 'Disconnect' : 'Connect'}
                    disabled={connecting || (!state.running && !selected)}
                    onClick={handleConnectToggle}
                    style={{ width: 34, height: 34, borderRadius: 9999, padding: 0 }}
                    className={`flex items-center justify-center ${orbCls}`}
                  >
                    <PowerIcon className="size-4" />
                  </GlassButton>

                  <GlassButton
                    key={`scroll-top-${theme}`}
                    size="sm"
                    material="clear"
                    pull={false}
                    aria-label="Scroll to top"
                    onClick={scrollToTop}
                    style={{ width: 30, height: 30, borderRadius: 9999, padding: 0 }}
                    className="flex items-center justify-center"
                  >
                    <ArrowUpIcon className="size-3.5" />
                  </GlassButton>
                </div>
              </div>
            </div>
          )}

          {view === 'home' ? (
            <div className="mx-auto grid w-full max-w-[580px] grid-cols-1 gap-3.5 pb-6 md:h-full md:max-w-[1040px] md:grid-cols-[345px_minmax(0,1fr)] md:gap-5 md:pb-0 lg:grid-cols-[370px_minmax(0,1fr)]">
              {/* Left Column: Orb + Import + Live Traffic & Quick Routing (overflow-x-hidden fixes horizontal scrollbar) */}
              <div className="flex flex-col gap-3 overflow-x-hidden px-0.5 md:sticky md:top-0 md:max-h-[calc(100dvh-5.5rem)] md:overflow-y-auto">
                {/* Circular Liquid Glass Connect Orb Card */}
                <section
                  className={`relative flex flex-col items-center gap-3.5 overflow-hidden squircle squircle-card border px-4 py-5 ${panelCls}`}
                >
                  <div
                    aria-hidden
                    className="pointer-events-none absolute top-2 size-44 rounded-full transition-opacity duration-300"
                    style={{
                      background: connecting
                        ? 'radial-gradient(circle, rgba(251,191,36,0.28) 0%, rgba(245,158,11,0.10) 42%, transparent 72%)'
                        : state.running
                          ? 'radial-gradient(circle, rgba(16,185,129,0.32) 0%, rgba(52,211,153,0.11) 42%, transparent 72%)'
                          : state.last_error
                            ? 'radial-gradient(circle, rgba(244,63,94,0.28) 0%, rgba(244,63,94,0.09) 42%, transparent 72%)'
                            : isDark
                              ? 'radial-gradient(circle, rgba(255,255,255,0.08) 0%, transparent 68%)'
                              : 'radial-gradient(circle, rgba(0,0,0,0.06) 0%, transparent 68%)',
                    }}
                  />
<div className="relative flex items-center justify-center p-1.5">
                    {(connecting || state.running) && (
                      <span
                        aria-hidden
                        className={`pointer-events-none absolute inset-0 rounded-full border ${
                          connecting
                            ? 'animate-ping border-amber-400/45'
                            : 'border-emerald-300/35 shadow-[0_0_18px_rgba(52,211,153,0.22)]'
                        }`}
                      />
                    )}

                    <GlassButton
                      key={`orb-${theme}-${state.running}-${connecting}`}
                      size="lg"
                      material={orbMaterial}
                      pull={false}
                      aria-label={state.running ? 'Disconnect' : 'Connect'}
                      disabled={connecting || (!state.running && !selected)}
                      onClick={handleConnectToggle}
                      style={{ width: 96, height: 96, borderRadius: 9999, padding: 0 }}
                      className={`flex items-center justify-center transition-all duration-200 ${orbCls}`}
                    >
                      <PowerIcon
                        className={`size-9 transition-transform duration-200 ${
                          connecting
                            ? 'animate-pulse'
                            : state.running
                              ? 'drop-shadow-[0_0_10px_rgba(255,255,255,0.55)]'
                              : ''
                        }`}
                      />
                    </GlassButton>
                  </div>

                  <div className="relative flex flex-col items-center gap-0.5 text-center">
                    <p
                      className={`text-sm font-semibold ${
                        connecting
                          ? 'text-amber-400'
                          : state.running
                            ? 'text-emerald-600 dark:text-emerald-400'
                            : ''
                      }`}
                    >
                      {connecting
                        ? 'Connecting...'
                        : state.running
                          ? 'Connected'
                          : 'Disconnected'}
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
                        {selected ? 'Tap orb to connect' : 'Paste link or scan QR'}
                      </p>
                    )}
                  </div>

                  <div
                    className={`relative flex w-full items-center gap-2.5 squircle squircle-inner border px-3 py-2 ${glassSummaryCardCls}`}
                  >
                    {selected ? (
                      <>
                        <FlagIcon code={selected.country} className="size-7" />
                        <div className="min-w-0 flex-1">
                          <p className="truncate text-xs font-semibold">
                            {cleanName(selected.name)}
                          </p>
                          <p className={`truncate text-[11px] tabular-nums ${mutedText}`}>
                            {modeLabel} · {selected.protocol}
                            {selected.security && selected.security !== 'NONE'
                              ? ` · ${selected.security}`
                              : ''}
                          </p>
                        </div>
                      </>
                    ) : (
                      <p className={`w-full text-center text-xs ${mutedText}`}>
                        No server selected
                      </p>
                    )}
                  </div>
                </section>

                {/* Error Diagnostics Card */}
                {state.last_error && (
                  <section
                    role="alert"
                    className={`flex flex-col gap-2 squircle squircle-card border border-rose-500/35 p-3.5 backdrop-blur-xl ${
                      isDark ? 'bg-rose-950/35' : 'bg-rose-50/90'
                    }`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="flex items-center gap-2 text-rose-500">
                        <AlertIcon className="size-4 shrink-0" />
                        <span className="text-xs font-semibold">Connection Error</span>
                      </div>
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
                      className={`max-h-24 overflow-y-auto squircle squircle-sm border border-rose-500/20 px-2.5 py-2 font-mono text-[11px] whitespace-pre-wrap break-all select-text ${
                        isDark ? 'bg-black/40 text-rose-300' : 'bg-white/90 text-rose-700'
                      }`}
                    >
                      {state.last_error}
                    </div>

                    <div className="flex items-center justify-end gap-3 pt-0.5">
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
                        Open Core Logs
                      </button>
                    </div>
                  </section>
                )}

                {/* Import Bar + Quick Paste & QR */}
                <form onSubmit={handleImportSubmit} className="flex w-full items-center gap-2 p-0.5">
                  <div className="min-w-0 flex-1">
                    <GlassInput
                      key={`import-in-${theme}`}
                      size="md"
                      aria-label="Config or subscription link"
                      placeholder="Paste link or press Ctrl+V..."
                      value={importText}
                      onValueChange={(val) => setImportText(val)}
                      start={<LinkIcon />}
                      className="w-full"
                    />
                  </div>

                  {importText.trim() ? (
                    <GlassButton
                      key={`import-btn-${theme}`}
                      type="submit"
                      size="md"
                      material="tinted"
                      pull={false}
                      disabled={busy}
                      className="shrink-0 whitespace-nowrap bg-neutral-900 text-white dark:bg-white dark:text-neutral-950"
                    >
                      Import
                    </GlassButton>
                  ) : (
                    <GlassButtonGroup key={`quick-imp-${theme}`} aria-label="Quick import" size="md">
                      <GlassButtonGroupItem
                        reveal="Paste"
                        disabled={busy}
                        onClick={() => void handlePasteFromClipboard()}
                      >
                        <ClipboardIcon />
                      </GlassButtonGroupItem>
                      <GlassButtonGroupSeparator />
                      <GlassButtonGroupItem
                        reveal="QR"
                        disabled={busy}
                        onClick={() => setQrOpen(true)}
                      >
                        <QrCodeIcon />
                      </GlassButtonGroupItem>
                    </GlassButtonGroup>
                  )}
                </form>

                {/* Live Traffic & Quick Routing Card (fills left column cleanly) */}
                <LiveTrafficCard
                  running={state.running}
                  isDark={isDark}
                  theme={theme}
                  proxyMode={state.config.proxy_mode}
                  bypassIran={state.config.bypass_iran}
                  panelCls={panelCls}
                  subtleBorder={subtleBorder}
                  mutedText={mutedText}
                  onModeChange={(m) => void handleModeChange(m)}
                  onBypassChange={(c) => void handleBypassChange(c)}
                />

                <div
                  className={`hidden items-center justify-between gap-2 px-1 pb-0.5 text-xs md:mt-auto md:flex ${mutedText}`}
                >
                  <span className="min-w-0 truncate">{cleanName(state.status)}</span>
                  <span className="shrink-0 font-mono tabular-nums">
                    127.0.0.1:{state.config.local_port}
                  </span>
                </div>
              </div>

              {/* Right Column: Floating Liquid Glass Subscription Cards (no redundant outer box) */}
              <div className="flex min-h-0 flex-col gap-2.5">
                <div className="flex shrink-0 items-center justify-between gap-2 px-0.5 py-0.5">
                  <div className="flex min-w-0 items-center gap-2">
                    <span className={`truncate text-xs font-medium ${mutedText}`}>
                      {serverGroups.length > 1
                        ? `${serverGroups.length} Subs · ${totalRealServers} Servers`
                        : `Servers (${totalRealServers})`}
                    </span>
                    {serverGroups.length > 1 && (
                      <GlassButton
                        key={`expand-all-${theme}`}
                        size="sm"
                        material="clear"
                        pull={false}
                        onClick={toggleAllGroups}
                        className="shrink-0 text-[11px]"
                      >
                        {allGroupsOpen ? 'Collapse' : 'Expand'}
                      </GlassButton>
                    )}
                  </div>

                  <GlassButtonGroup key={`srv-act-${theme}`} aria-label="Server actions" size="sm">
                    <GlassButtonGroupItem
                      reveal="Search"
                      disabled={state.config.profiles.length === 0}
                      onClick={() => {
                        setSearchOpen((prev) => {
                          if (prev) setSearchQuery('')
                          return !prev
                        })
                      }}
                    >
                      <SearchIcon />
                    </GlassButtonGroupItem>
                    <GlassButtonGroupItem
                      reveal="Ping"
                      disabled={pinging || state.config.profiles.length === 0}
                      onClick={() => void handlePingAll()}
                    >
                      <ZapIcon />
                    </GlassButtonGroupItem>
                    {state.config.subscriptions.length > 0 && (
                      <GlassButtonGroupItem
                        reveal="Update"
                        disabled={busy}
                        onClick={() => void handleUpdateSubs()}
                      >
                        <RefreshIcon />
                      </GlassButtonGroupItem>
                    )}
                    <GlassButtonGroupSeparator />
                    <GlassButtonGroupItem
                      reveal="Sort"
                      disabled={state.config.profiles.length < 2}
                      onClick={() => void handleSortPing()}
                    >
                      <ArrowDownIcon />
                    </GlassButtonGroupItem>
                  </GlassButtonGroup>
                </div>

                {searchOpen && (
                  <div className="shrink-0 px-0.5">
                    <GlassInput
                      key={`srv-search-${theme}`}
                      size="sm"
                      aria-label="Filter servers"
                      placeholder="Filter by country, name, or protocol..."
                      value={searchQuery}
                      onValueChange={(val) => setSearchQuery(val)}
                      start={<SearchIcon />}
                      className="w-full"
                    />
                  </div>
                )}

                <div className="flex flex-col gap-3 pb-2 md:min-h-0 md:flex-1 md:overflow-y-auto md:pr-0.5">
                  {serverGroups.length === 0 ? (
                    <section
                      className={`flex min-h-40 flex-col items-center justify-center gap-2 squircle squircle-card border px-4 text-center text-xs ${panelCls} ${mutedText}`}
                    >
                      {normalizedQuery ? (
                        <p>No servers matching &ldquo;{searchQuery}&rdquo;.</p>
                      ) : (
                        <>
                          <p>No servers yet.</p>
                          <p className="text-[11px]">
                            Press <span className="font-mono font-semibold">Ctrl+V</span>, tap Paste,
                            or scan a QR code to get started.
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
                        <div
                          key={group.key}
                          className={`relative overflow-hidden squircle squircle-card border transition-all ${glassSummaryCardCls}`}
                        >
                          <span
                            aria-hidden
                            className="pointer-events-none absolute inset-x-4 top-0 h-px bg-gradient-to-r from-transparent via-white/30 to-transparent"
                          />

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
                            className={`flex w-full cursor-pointer flex-col gap-2 px-3 py-2.5 text-left transition-colors ${
                              isDark ? 'hover:bg-white/[0.04]' : 'hover:bg-white/60'
                            }`}
                          >
                            <div className="flex w-full items-center justify-between gap-2">
                              <div className="flex min-w-0 flex-1 items-center gap-2.5">
                                <GlassButton
                                  key={`grp-btn-${group.key}-${theme}`}
                                  size="sm"
                                  material="clear"
                                  pull={false}
                                  aria-label={open ? 'Collapse group' : 'Expand group'}
                                  onClick={(e) => {
                                    e.stopPropagation()
                                    toggleGroup(group.key)
                                  }}
                                  style={{ width: 26, height: 26, borderRadius: 9999, padding: 0 }}
                                  className="flex shrink-0 items-center justify-center"
                                >
                                  <ChevronDownIcon
                                    className={`size-3.5 transition-transform duration-200 ${
                                      open ? 'rotate-0' : '-rotate-90'
                                    }`}
                                  />
                                </GlassButton>

                                <span className="truncate text-xs font-semibold">
                                  {group.title}
                                </span>

                                {hasSelected && (
                                  <span
                                    className={`size-1.5 shrink-0 rounded-full ${
                                      state.running
                                        ? 'bg-emerald-400 shadow-[0_0_6px_rgba(52,211,153,0.85)]'
                                        : 'bg-neutral-400'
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
                                  <span className="rounded-full bg-amber-500/15 px-2 py-0.5 text-[10px] font-medium text-amber-500">
                                    {exp}
                                  </span>
                                )}
                                <span
                                  className={`rounded-full px-2 py-0.5 font-mono text-[10px] font-semibold tabular-nums ${
                                    isDark
                                      ? 'bg-white/[0.09] text-neutral-200'
                                      : 'bg-black/[0.06] text-neutral-700'
                                  }`}
                                >
                                  {group.items.length}
                                </span>
                              </div>
                            </div>

                            {hasQuota && info && (
                              <div className="flex w-full items-center gap-2 pl-9">
                                <div className="h-1 flex-1 overflow-hidden rounded-full bg-neutral-500/20">
                                  <div
                                    className={`h-full rounded-full ${
                                      frac > 0.85
                                        ? 'bg-rose-500'
                                        : frac > 0.65
                                          ? 'bg-amber-500'
                                          : 'bg-emerald-400'
                                    }`}
                                    style={{ width: `${Math.max(3, frac * 100)}%` }}
                                  />
                                </div>
                                <span
                                  className={`shrink-0 font-mono text-[10px] tabular-nums ${mutedText}`}
                                >
                                  {formatBytes(used)} / {formatBytes(info.total)}
                                </span>
                              </div>
                            )}
                          </div>

                          {open && (
                            <div className={`border-t ${subtleBorder}`}>
                              {group.infoNotices.length > 0 && (
                                <div
                                  className={`flex flex-wrap items-center gap-x-3 gap-y-1 border-b px-3 py-1.5 text-[11px] ${subtleBorder} ${
                                    isDark ? 'bg-white/[0.025]' : 'bg-black/[0.02]'
                                  } ${mutedText}`}
                                >
                                  <InfoIcon className="size-3.5 shrink-0 text-emerald-500/80" />
                                  {group.infoNotices.map((notice, ni) => (
                                    <span key={ni} className="truncate font-medium">
                                      {notice}
                                    </span>
                                  ))}
                                </div>
                              )}

                              <ul className="flex flex-col gap-0.5 p-1.5">
                                {group.items.map(({ profile: p, index: idx }) => {
                                  const isSel = state.config.selected_index === idx
                                  return (
                                    <li
                                      key={`${p.uri}-${idx}`}
                                      onClick={() => void handleSelectServer(idx)}
                                      onDoubleClick={() => void handleDoubleClickServer(idx)}
                                      className={`group flex cursor-pointer items-center justify-between gap-2 squircle squircle-row px-2.5 py-2 transition-colors ${
                                        isSel
                                          ? isDark
                                            ? 'bg-white/[0.11] ring-1 ring-white/[0.16]'
                                            : 'bg-black/[0.06] ring-1 ring-black/[0.1]'
                                          : isDark
                                            ? 'hover:bg-white/[0.05]'
                                            : 'hover:bg-black/[0.03]'
                                      }`}
                                    >
                                      <div className="flex min-w-0 flex-1 items-center gap-2.5">
                                        <FlagIcon code={p.country} className="size-6" />
                                        <span className="truncate text-[13px] font-medium">
                                          {cleanName(p.name)}
                                        </span>
                                      </div>

                                      <div className="flex shrink-0 items-center gap-2 sm:gap-2.5">
                                        {p.ping_ms !== null && (
                                          <span
                                            className={`font-mono text-xs tabular-nums ${pingColorCls(p.ping_ms)}`}
                                          >
                                            {p.ping_ms} ms
                                          </span>
                                        )}
                                        <span
                                          className={`hidden text-[11px] sm:inline ${mutedText}`}
                                        >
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
                  className={`flex shrink-0 items-center justify-between gap-2 px-1 text-xs md:hidden ${mutedText}`}
                >
                  <span className="min-w-0 truncate">{cleanName(state.status)}</span>
                  <span className="shrink-0 font-mono tabular-nums">
                    127.0.0.1:{state.config.local_port}
                  </span>
                </footer>
              </div>
            </div>
          ) : (
            <div className="mx-auto grid w-full max-w-[640px] grid-cols-1 gap-3 pb-6 md:max-w-[1040px] md:grid-cols-2 md:items-start md:gap-5">
              <div className="flex flex-col gap-3">
                <section
                  className={`flex flex-col gap-3 squircle squircle-card border p-4 sm:flex-row sm:items-center sm:justify-between ${panelCls}`}
                >
                  <div className="min-w-0">
                    <p className="text-sm font-medium">Theme</p>
                    <p className={`text-xs ${mutedText}`}>Black, Dark, or Light appearance</p>
                  </div>
                  <div className="shrink-0">
                    <GlassTabs
                      key={`theme-tabs-${theme}`}
                      aria-label="Theme"
                      size="sm"
                      value={theme}
                      onValueChange={handleThemeChange}
                      options={[
                        { value: 'PitchBlack', label: 'Black' },
                        { value: 'Dark', label: 'Dark' },
                        { value: 'Light', label: 'Light' },
                      ]}
                    />
                  </div>
                </section>

                <section className={`flex flex-col gap-4 squircle squircle-card border p-4 ${panelCls}`}>
                  <div className="flex flex-col gap-3 sm:flex-row sm:items-center sm:justify-between">
                    <div className="min-w-0">
                      <p className="text-sm font-medium">Routing Mode</p>
                      <p className={`text-xs ${mutedText}`}>
                        How Windows traffic enters the tunnel
                      </p>
                    </div>
                    <div className="shrink-0">
                      <GlassTabs
                        key={`mode-tabs-${theme}`}
                        aria-label="Routing mode"
                        size="sm"
                        value={state.config.proxy_mode}
                        onValueChange={handleModeChange}
                        options={[
                          { value: 'SystemProxy', label: 'System' },
                          { value: 'Tun', label: 'TUN' },
                          { value: 'LocalOnly', label: 'Local' },
                        ]}
                      />
                    </div>
                  </div>

                  <div className={`border-t pt-3.5 ${subtleBorder}`}>
                    <Switch
                      key={`bypass-sw-${theme}`}
                      label="Bypass .ir domains & local network"
                      description="Direct connection for Iranian sites and LAN IPs"
                      checked={state.config.bypass_iran}
                      onChange={handleBypassChange}
                      theme={isDark ? 'dark' : 'light'}
                      color="#10b981"
                      size="sm"
                    />
                  </div>

                  <div className={`flex flex-col gap-2.5 border-t pt-3.5 ${subtleBorder}`}>
                    <div>
                      <p className="text-sm font-medium">Direct Bypass (Domains &amp; IPs)</p>
                      <p className={`text-xs ${mutedText}`}>
                        Direct system internet without VPN (domains, IPs, CIDR)
                      </p>
                    </div>

                    <form
                      onSubmit={handleAddBypassRule}
                      className="flex w-full items-center gap-2.5 p-0.5"
                    >
                      <div className="min-w-0 flex-1">
                        <GlassInput
                          key={`bypass-in-${theme}`}
                          size="md"
                          aria-label="Direct domain or IP"
                          placeholder="digikala.com, 185.143.232.0/22..."
                          value={bypassInput}
                          onValueChange={(val) => setBypassInput(val)}
                          className="w-full"
                        />
                      </div>
                      <GlassButton
                        key={`bypass-add-${theme}`}
                        type="submit"
                        size="md"
                        material="tinted"
                        pull={false}
                        disabled={!bypassInput.trim()}
                        className="shrink-0 whitespace-nowrap bg-neutral-900 text-white dark:bg-white dark:text-neutral-950"
                      >
                        Add
                      </GlassButton>
                    </form>

                    {state.config.bypass_rules.length > 0 && (
                      <div className="flex flex-wrap gap-1.5 pt-0.5">
                        {state.config.bypass_rules.map((rule) => (
                          <span
                            key={rule}
                            className={`inline-flex items-center gap-1.5 squircle squircle-sm border px-2.5 py-1 font-mono text-xs ${subtleBorder} ${
                              isDark ? 'bg-white/[0.04]' : 'bg-black/[0.03]'
                            }`}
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
                <section className={`flex flex-col gap-3 squircle squircle-card border p-4 ${panelCls}`}>
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <p className="text-sm font-medium">
                      Subscriptions ({state.config.subscriptions.length})
                    </p>
                    <GlassButton
                      key={`clear-srv-${theme}`}
                      size="sm"
                      material="tinted"
                      pull={false}
                      disabled={state.config.profiles.length === 0}
                      onClick={handleClearServers}
                      icon={<DeleteIcon />}
                      iconPosition="start"
                      className="shrink-0 whitespace-nowrap bg-rose-600/90 text-white"
                    >
                      Clear Servers
                    </GlassButton>
                  </div>

                  {state.config.subscriptions.length === 0 ? (
                    <p className={`text-xs ${mutedText}`}>No subscriptions saved yet.</p>
                  ) : (
                    <div className="flex flex-col gap-2.5">
                      {state.config.subscriptions.map((url) => {
                        const info = state.config.sub_infos.find((s) => s.url === url)
                        const used = info ? info.upload + info.download : 0
                        const frac = info && info.total > 0 ? Math.min(1, used / info.total) : 0
                        const exp = info ? formatExpire(info.expire) : null
                        const count = state.config.profiles.filter(
                          (p) => p.sub_url === url && !isInfoProfile(p),
                        ).length

                        return (
                          <div key={url} className={`squircle squircle-inner border p-3 ${glassSummaryCardCls}`}>
                            <div className="flex items-center justify-between gap-2">
                              <div className="min-w-0">
                                <p className="truncate text-xs font-semibold">
                                  {subDisplayName(url, info)}
                                  <span className={`ml-2 font-mono font-normal ${mutedText}`}>
                                    ({count})
                                  </span>
                                  {exp ? (
                                    <span className="ml-2 font-normal text-amber-500">{exp}</span>
                                  ) : null}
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
                                <div className="h-1.5 w-full overflow-hidden rounded-full bg-neutral-500/20">
                                  <div
                                    className={`h-full rounded-full ${
                                      frac > 0.85
                                        ? 'bg-rose-500'
                                        : frac > 0.65
                                          ? 'bg-amber-500'
                                          : 'bg-emerald-400'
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

                <section className={`flex flex-col gap-2.5 squircle squircle-card border p-4 ${panelCls}`}>
                  <div className="flex items-center justify-between gap-2">
                    <p className="text-sm font-medium">Core Logs</p>
                    <GlassButtonGroup key={`log-act-${theme}`} aria-label="Log actions" size="sm">
                      <GlassButtonGroupItem
                        reveal="Copy"
                        disabled={state.logs.length === 0}
                        onClick={handleCopyLogs}
                      >
                        <CopyIcon />
                      </GlassButtonGroupItem>
                      <GlassButtonGroupItem
                        reveal="Clear"
                        disabled={state.logs.length === 0}
                        onClick={handleClearLogs}
                      >
                        <DeleteIcon />
                      </GlassButtonGroupItem>
                    </GlassButtonGroup>
                  </div>

                  <div
                    className={`max-h-56 overflow-y-auto squircle squircle-inner border p-3 font-mono text-[11px] leading-relaxed select-text md:max-h-72 ${subtleBorder} ${
                      isDark ? 'bg-black/40' : 'bg-neutral-100'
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

        <GlassToaster side="bottom" align="end" />
      </div>
    </GlassSurfaceProvider>
  )
}
