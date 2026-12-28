import { invoke } from '@tauri-apps/api/core'
import { HugeiconsIcon } from '@hugeicons/react'
import {
  ArrowDown02Icon,
  Cancel01Icon,
  CopyIcon,
  Delete02Icon,
  Home03Icon,
  Link02Icon,
  PlayIcon,
  RotateCcwIcon,
  SlidersHorizontalIcon,
  ZapIcon,
} from '@hugeicons/core-free-icons'
import { useCallback, useEffect, useState } from 'react'

import {
  GlassButton,
  GlassButtonGroup,
  GlassButtonGroupItem,
  GlassButtonGroupSeparator,
  GlassTabs,
} from '@/components/liquid-glass'
import { Switch } from '@/components/liquid-glass/controls/Switch'
import { GlassInput } from '@/components/liquid-glass/glass-input'
import { GlassToaster, toast } from '@/components/liquid-glass/glass-toast'
import { FlagIcon } from '@/FlagIcon'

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
  theme: ThemeMode
}

interface BackendState {
  config: AppConfig
  running: boolean
  status: string
  connected_secs: number | null
  logs: string[]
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
    theme: 'PitchBlack',
  },
  running: false,
  status: 'Ready',
  connected_secs: null,
  logs: [],
}

const COLS = 13
const ROWS = 7
const fade = (col: number, row: number) => {
  const d = Math.hypot((col - (COLS - 1) / 2) / (COLS / 2), (row - (ROWS - 1) / 2) / (ROWS / 2))
  return Math.min(1, Math.max(0, (1 - d) / 0.5))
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
  return bytes >= gb ? `${(bytes / gb).toFixed(2)} GB` : `${(bytes / mb).toFixed(1)} MB`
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

export default function App() {
  const [state, setState] = useState<BackendState>(DEFAULT_STATE)
  const [view, setView] = useState<'home' | 'settings'>('home')
  const [importText, setImportText] = useState('')
  const [busy, setBusy] = useState(false)
  const [pinging, setPinging] = useState(false)

  const syncState = useCallback(async () => {
    try {
      const next = await invoke<BackendState>('get_state')
      setState(next)
    } catch {
      // ignore initial boot poll errors
    }
  }, [])

  useEffect(() => {
    void syncState()
  }, [syncState])

  // Tick only while connected (0% CPU when disconnected)
  useEffect(() => {
    if (!state.running) return
    const id = window.setInterval(() => {
      void syncState()
    }, 1000)
    return () => window.clearInterval(id)
  }, [state.running, syncState])

  // Apply Tailwind dark class for PitchBlack / Dark / Light themes
  const theme = state.config.theme
  const isDark = theme !== 'Light'
  useEffect(() => {
    const root = document.documentElement
    if (isDark) root.classList.add('dark')
    else root.classList.remove('dark')
  }, [isDark])

  const selected =
    state.config.selected_index !== null
      ? state.config.profiles[state.config.selected_index] ?? null
      : null

  const modeLabel =
    state.config.proxy_mode === 'SystemProxy'
      ? 'System'
      : state.config.proxy_mode === 'Tun'
        ? 'TUN'
        : 'Local'

  const handleConnectToggle = async () => {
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
    setBusy(true)
    try {
      const next = await invoke<BackendState>('connect', { index: state.config.selected_index })
      setState(next)
      if (next.running) {
        toast.success('Connected', {
          description: selected ? cleanName(selected.name) : undefined,
        })
      } else {
        toast.error('Core exited', { description: 'Check Core Logs in Settings.' })
      }
    } catch (err) {
      toast.error('Connection failed', { description: String(err) })
    } finally {
      setBusy(false)
    }
  }

  const handleImport = async (e?: React.FormEvent) => {
    e?.preventDefault()
    const raw = importText.trim()
    if (!raw || busy) return
    setBusy(true)
    try {
      const res = await invoke<{ state: BackendState; count: number }>('import_link', { input: raw })
      setState(res.state)
      setImportText('')
      toast.success(`Imported ${res.count} server(s)`)
    } catch (err) {
      toast.error('Import failed', { description: String(err) })
    } finally {
      setBusy(false)
    }
  }

  const handleUpdateSubs = async () => {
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
    if (pinging || state.config.profiles.length === 0) return
    setPinging(true)
    try {
      const next = await invoke<BackendState>('ping_all')
      setState(next)
      toast.info('Ping test complete')
    } catch (err) {
      toast.error(String(err))
    } finally {
      setPinging(false)
    }
  }

  const handleSortPing = async () => {
    const next = await invoke<BackendState>('sort_by_ping')
    setState(next)
    toast('Sorted by lowest ping')
  }

  const handleSelectServer = async (index: number) => {
    const next = await invoke<BackendState>('select_server', { index })
    setState(next)
  }

  const handleDoubleClickServer = async (index: number) => {
    setBusy(true)
    try {
      const next = await invoke<BackendState>('connect', { index })
      setState(next)
      if (next.running) {
        const p = next.config.profiles[index]
        toast.success('Connected', { description: p ? cleanName(p.name) : undefined })
      }
    } catch (err) {
      toast.error('Connection failed', { description: String(err) })
    } finally {
      setBusy(false)
    }
  }

  const handleDeleteServer = async (index: number) => {
    const next = await invoke<BackendState>('delete_server', { index })
    setState(next)
  }

  const handleClearServers = async () => {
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
    const next = await invoke<BackendState>('set_theme', { theme: nextTheme })
    setState(next)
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

  const handleCopyLogs = async () => {
    await navigator.clipboard.writeText(state.logs.join('\n'))
    toast.success('Logs copied')
  }

  const handleClearLogs = async () => {
    const next = await invoke<BackendState>('clear_logs')
    setState(next)
  }

  // Neutral theme classes: Black / Dark / Light
  const bgPage =
    theme === 'PitchBlack'
      ? 'bg-[#070709] text-neutral-100'
      : theme === 'Dark'
        ? 'bg-[#16171b] text-neutral-100'
        : 'bg-[#f5f6f8] text-neutral-900'

  const panelCls =
    theme === 'PitchBlack'
      ? 'bg-[#111114] border-white/[0.08]'
      : theme === 'Dark'
        ? 'bg-[#1f2128] border-white/[0.09]'
        : 'bg-white border-black/[0.08]'

  const subtleBorder = isDark ? 'border-white/[0.08]' : 'border-black/[0.08]'
  const mutedText = isDark ? 'text-neutral-400' : 'text-neutral-500'

  return (
    <div className={`relative isolate grid h-dvh grid-rows-[auto_minmax(0,1fr)] overflow-hidden transition-colors duration-200 ${bgPage}`}>
      {/* Subtle neutral grid behind top controls so clear glass refracts crisply */}
      <div
        aria-hidden
        className="pointer-events-none absolute top-28 left-1/2 -z-10 grid -translate-x-1/2 -translate-y-1/2 grid-cols-[repeat(13,44px)]"
      >
        {Array.from({ length: COLS * ROWS }, (_, i) => (
          <span
            key={i}
            className="relative size-11"
            style={{ opacity: fade(i % COLS, Math.floor(i / COLS)) * 0.65 }}
          >
            <span className="absolute inset-x-0 top-0 h-px bg-black/[0.07] dark:bg-white/[0.07]" />
            <span className="absolute inset-y-0 left-0 w-px bg-black/[0.07] dark:bg-white/[0.07]" />
          </span>
        ))}
      </div>

      {/* Top Navigation Bar (40px row) */}
      <header className={`flex h-16 items-center justify-between border-b px-5 ${subtleBorder}`}>
        <div className="flex items-center gap-2.5">
          <span
            className={`size-2.5 rounded-full transition-colors ${
              state.running ? 'bg-emerald-500 shadow-[0_0_8px_rgba(16,185,129,0.7)]' : 'bg-neutral-500/60'
            }`}
          />
          <span className="text-sm font-semibold tracking-tight">RustProxy</span>
          <span className={`text-xs ${mutedText}`}>0.9.0</span>
        </div>

        <GlassTabs
          aria-label="Navigation"
          size="md"
          value={view}
          onValueChange={(v) => setView(v as 'home' | 'settings')}
          options={[
            { value: 'home', label: 'Home', icon: <HugeiconsIcon icon={Home03Icon} /> },
            { value: 'settings', label: 'Settings', icon: <HugeiconsIcon icon={SlidersHorizontalIcon} /> },
          ]}
        />
      </header>

      {/* Centered Responsive Content */}
      <main className="min-h-0 overflow-hidden px-4 py-4">
        <div className="mx-auto flex h-full max-w-[540px] flex-col gap-3">
          {view === 'home' ? (
            <>
              {/* 1. Connection Panel */}
              <section className={`flex items-center justify-between gap-3 rounded-2xl border p-4 ${panelCls}`}>
                <div className="flex min-w-0 items-center gap-3">
                  {selected ? (
                    <>
                      <FlagIcon code={selected.country} className="h-5 w-7" />
                      <div className="min-w-0">
                        <p className="truncate text-sm font-semibold">{cleanName(selected.name)}</p>
                        <p className={`truncate text-xs tabular-nums ${mutedText}`}>
                          {modeLabel} · {selected.protocol}
                          {state.running && state.connected_secs !== null
                            ? ` · ${formatUptime(state.connected_secs)}`
                            : ''}
                          {selected.ping_ms !== null ? ` · ${selected.ping_ms} ms` : ''}
                        </p>
                      </div>
                    </>
                  ) : (
                    <div>
                      <p className="text-sm font-semibold">No server selected</p>
                      <p className={`text-xs ${mutedText}`}>Paste a config or subscription link below</p>
                    </div>
                  )}
                </div>

                <GlassButton
                  size="md"
                  material="tinted"
                  disabled={busy}
                  onClick={handleConnectToggle}
                  icon={<HugeiconsIcon icon={state.running ? Cancel01Icon : PlayIcon} />}
                  iconPosition="start"
                  className={
                    state.running
                      ? 'bg-rose-600 text-white'
                      : 'bg-emerald-600 text-white'
                  }
                >
                  {state.running ? 'Disconnect' : 'Connect'}
                </GlassButton>
              </section>

              {/* 2. Import Row (48px row: GlassInput lg + GlassButton lg) */}
              <form onSubmit={handleImport} className="flex items-center gap-2">
                <GlassInput
                  size="lg"
                  aria-label="Config or subscription link"
                  placeholder="Paste vless, vmess, trojan, ss, or Sub URL..."
                  value={importText}
                  onValueChange={(val) => setImportText(val)}
                  start={<HugeiconsIcon icon={Link02Icon} />}
                  className="min-w-0 flex-1"
                />
                <GlassButton
                  type="submit"
                  size="lg"
                  material="tinted"
                  disabled={busy || !importText.trim()}
                  className="bg-neutral-900 text-white dark:bg-white dark:text-neutral-950"
                >
                  Import
                </GlassButton>
              </form>

              {/* 3. Server List Header + GlassButtonGroup */}
              <div className="flex items-center justify-between pt-1">
                <span className={`text-xs font-medium ${mutedText}`}>
                  Servers ({state.config.profiles.length})
                </span>

                <GlassButtonGroup aria-label="Server actions" size="sm">
                  <GlassButtonGroupItem
                    reveal="Ping"
                    disabled={pinging || state.config.profiles.length === 0}
                    onClick={handlePingAll}
                  >
                    <HugeiconsIcon icon={ZapIcon} />
                  </GlassButtonGroupItem>
                  {state.config.subscriptions.length > 0 && (
                    <GlassButtonGroupItem
                      reveal="Update"
                      disabled={busy}
                      onClick={handleUpdateSubs}
                    >
                      <HugeiconsIcon icon={RotateCcwIcon} />
                    </GlassButtonGroupItem>
                  )}
                  <GlassButtonGroupSeparator />
                  <GlassButtonGroupItem
                    reveal="Sort"
                    disabled={state.config.profiles.length < 2}
                    onClick={handleSortPing}
                  >
                    <HugeiconsIcon icon={ArrowDown02Icon} />
                  </GlassButtonGroupItem>
                </GlassButtonGroup>
              </div>

              {/* 4. Scrollable Neutral Server List */}
              <section className={`flex min-h-0 flex-1 flex-col overflow-hidden rounded-2xl border ${panelCls}`}>
                <div className="min-h-0 flex-1 overflow-y-auto p-1.5">
                  {state.config.profiles.length === 0 ? (
                    <div className={`flex h-full items-center justify-center text-xs ${mutedText}`}>
                      No servers yet. Paste a link above and press Import.
                    </div>
                  ) : (
                    <ul className="flex flex-col gap-1">
                      {state.config.profiles.map((p, idx) => {
                        const isSel = state.config.selected_index === idx
                        const pingColor =
                          p.ping_ms === null
                            ? ''
                            : p.ping_ms < 200
                              ? 'text-emerald-500'
                              : p.ping_ms < 550
                                ? 'text-amber-500'
                                : 'text-rose-500'
                        return (
                          <li
                            key={`${p.uri}-${idx}`}
                            onClick={() => void handleSelectServer(idx)}
                            onDoubleClick={() => void handleDoubleClickServer(idx)}
                            className={`group flex cursor-pointer items-center justify-between gap-2 rounded-xl px-3 py-2.5 transition-colors ${
                              isSel
                                ? isDark
                                  ? 'bg-white/[0.09] ring-1 ring-white/[0.12]'
                                  : 'bg-black/[0.06] ring-1 ring-black/[0.08]'
                                : isDark
                                  ? 'hover:bg-white/[0.04]'
                                  : 'hover:bg-black/[0.03]'
                            }`}
                          >
                            <div className="flex min-w-0 items-center gap-2.5">
                              <FlagIcon code={p.country} />
                              <span className="truncate text-[13px] font-medium">
                                {cleanName(p.name)}
                              </span>
                            </div>

                            <div className="flex shrink-0 items-center gap-2.5">
                              {p.ping_ms !== null && (
                                <span className={`font-mono text-xs tabular-nums ${pingColor}`}>
                                  {p.ping_ms} ms
                                </span>
                              )}
                              <span className={`text-[11px] ${mutedText}`}>{p.protocol}</span>
                              <button
                                type="button"
                                aria-label="Remove server"
                                onClick={(e) => {
                                  e.stopPropagation()
                                  void handleDeleteServer(idx)
                                }}
                                className={`cursor-pointer rounded p-0.5 opacity-0 transition-opacity group-hover:opacity-70 hover:!opacity-100 ${mutedText}`}
                              >
                                <HugeiconsIcon icon={Cancel01Icon} className="size-3.5" />
                              </button>
                            </div>
                          </li>
                        )
                      })}
                    </ul>
                  )}
                </div>
              </section>

              <footer className={`flex items-center justify-between px-1 text-xs ${mutedText}`}>
                <span className="truncate">{state.status}</span>
                <span className="shrink-0 tabular-nums">127.0.0.1:{state.config.local_port}</span>
              </footer>
            </>
          ) : (
            /* Settings View */
            <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto pr-0.5">
              {/* Theme */}
              <section className={`flex items-center justify-between gap-3 rounded-2xl border p-4 ${panelCls}`}>
                <div>
                  <p className="text-sm font-medium">Theme</p>
                  <p className={`text-xs ${mutedText}`}>Black, Dark, or Light appearance</p>
                </div>
                <GlassTabs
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
              </section>

              {/* Routing Mode + Bypass */}
              <section className={`flex flex-col gap-4 rounded-2xl border p-4 ${panelCls}`}>
                <div className="flex items-center justify-between gap-3">
                  <div>
                    <p className="text-sm font-medium">Routing Mode</p>
                    <p className={`text-xs ${mutedText}`}>How Windows traffic enters the tunnel</p>
                  </div>
                  <GlassTabs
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

                <div className={`border-t pt-3 ${subtleBorder}`}>
                  <Switch
                    label="Bypass .ir domains & local network"
                    description="Direct connection for Iranian sites and LAN IPs"
                    checked={state.config.bypass_iran}
                    onChange={handleBypassChange}
                    theme={isDark ? 'dark' : 'light'}
                    color="#10b981"
                    size="sm"
                  />
                </div>
              </section>

              {/* Subscriptions */}
              <section className={`flex flex-col gap-3 rounded-2xl border p-4 ${panelCls}`}>
                <div className="flex items-center justify-between">
                  <p className="text-sm font-medium">
                    Subscriptions ({state.config.subscriptions.length})
                  </p>
                  <GlassButton
                    size="sm"
                    material="tinted"
                    disabled={state.config.profiles.length === 0}
                    onClick={handleClearServers}
                    icon={<HugeiconsIcon icon={Delete02Icon} />}
                    iconPosition="start"
                    className="bg-rose-600/90 text-white"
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

                      return (
                        <div key={url} className={`rounded-xl border p-3 ${subtleBorder}`}>
                          <div className="flex items-center justify-between gap-2">
                            <div className="min-w-0">
                              <p className="truncate text-xs font-semibold">
                                {info?.title || 'Subscription'}
                                {exp ? <span className="ml-2 font-normal text-amber-500">{exp}</span> : null}
                              </p>
                              <p className={`truncate text-[11px] ${mutedText}`}>{url}</p>
                            </div>
                            <button
                              type="button"
                              onClick={() => void handleRemoveSub(url)}
                              className="cursor-pointer text-xs font-medium text-rose-500 hover:underline"
                            >
                              Remove
                            </button>
                          </div>

                          {info && info.total > 0 && (
                            <div className="mt-2">
                              <div className="h-1.5 w-full overflow-hidden rounded-full bg-neutral-500/20">
                                <div
                                  className={`h-full rounded-full ${
                                    frac > 0.85 ? 'bg-rose-500' : frac > 0.65 ? 'bg-amber-500' : 'bg-emerald-500'
                                  }`}
                                  style={{ width: `${Math.max(3, frac * 100)}%` }}
                                />
                              </div>
                              <p className={`mt-1 text-[11px] tabular-nums ${mutedText}`}>
                                {formatBytes(used)} / {formatBytes(info.total)} ({Math.round(frac * 100)}%)
                              </p>
                            </div>
                          )}
                        </div>
                      )
                    })}
                  </div>
                )}
              </section>

              {/* Core Logs */}
              <section className={`flex flex-col gap-2.5 rounded-2xl border p-4 ${panelCls}`}>
                <div className="flex items-center justify-between">
                  <p className="text-sm font-medium">Core Logs</p>
                  <GlassButtonGroup aria-label="Log actions" size="sm">
                    <GlassButtonGroupItem
                      reveal="Copy"
                      disabled={state.logs.length === 0}
                      onClick={handleCopyLogs}
                    >
                      <HugeiconsIcon icon={CopyIcon} />
                    </GlassButtonGroupItem>
                    <GlassButtonGroupItem
                      reveal="Clear"
                      disabled={state.logs.length === 0}
                      onClick={handleClearLogs}
                    >
                      <HugeiconsIcon icon={Delete02Icon} />
                    </GlassButtonGroupItem>
                  </GlassButtonGroup>
                </div>

                <div
                  className={`max-h-44 overflow-y-auto rounded-xl border p-3 font-mono text-[11px] leading-relaxed select-text ${subtleBorder} ${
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
          )}
        </div>
      </main>

      <GlassToaster side="bottom" align="end" />
    </div>
  )
}
