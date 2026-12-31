import {
  useEffect,
  useState,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
} from 'react'

export interface NeutralButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  size?: 'sm' | 'md' | 'lg'
  variant?: 'default' | 'primary' | 'danger' | 'ghost'
  material?: string
  pull?: boolean
  icon?: ReactNode
  iconPosition?: 'start' | 'end'
}

export function Button({
  size = 'md',
  variant = 'default',
  material: _material,
  pull: _pull,
  icon,
  iconPosition = 'start',
  className = '',
  children,
  type = 'button',
  ...rest
}: NeutralButtonProps) {
  const sizeCls =
    size === 'sm'
      ? 'h-8 px-2.5 text-xs gap-1.5 rounded-lg'
      : size === 'lg'
        ? 'h-10 px-4 text-sm gap-2 rounded-xl'
        : 'h-9 px-3 text-xs gap-1.5 rounded-lg'

  const variantCls =
    variant === 'primary'
      ? 'bg-neutral-900 text-white border-neutral-900 hover:bg-neutral-800 dark:bg-neutral-100 dark:text-neutral-950 dark:border-neutral-100 dark:hover:bg-neutral-200'
      : variant === 'danger'
        ? 'bg-rose-600 text-white border-rose-600 hover:bg-rose-500'
        : variant === 'ghost'
          ? 'border-transparent hover:bg-neutral-900/5 dark:hover:bg-white/8'
          : 'border-neutral-200/90 bg-white text-neutral-800 hover:bg-neutral-100 dark:border-white/10 dark:bg-white/[0.04] dark:text-neutral-100 dark:hover:bg-white/[0.08]'

  return (
    <button
      type={type}
      className={`inline-flex cursor-pointer items-center justify-center border font-medium transition-colors active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-40 ${sizeCls} ${variantCls} ${className}`}
      {...rest}
    >
      {icon && iconPosition === 'start' && <span className="shrink-0">{icon}</span>}
      {children}
      {icon && iconPosition === 'end' && <span className="shrink-0">{icon}</span>}
    </button>
  )
}

export const GlassButton = Button

export interface SegmentedOption {
  value: string
  label: string
  icon?: ReactNode
}

export function SegmentedControl({
  value,
  onValueChange,
  options,
  'aria-label': ariaLabel,
}: {
  value: string
  onValueChange: (val: string) => void
  options: SegmentedOption[]
  'aria-label'?: string
}) {
  return (
    <div
      role="tablist"
      aria-label={ariaLabel}
      className="inline-flex items-center gap-0.5 rounded-lg border border-neutral-200/90 bg-neutral-100/90 p-0.5 dark:border-white/10 dark:bg-white/[0.04]"
    >
      {options.map((opt) => {
        const active = opt.value === value
        return (
          <button
            key={opt.value}
            type="button"
            role="tab"
            aria-selected={active}
            onClick={() => onValueChange(opt.value)}
            className={`inline-flex h-7 cursor-pointer items-center gap-1.5 rounded-md px-2.5 text-xs font-medium transition-colors ${
              active
                ? 'bg-white text-neutral-900 shadow-xs dark:bg-white/[0.12] dark:text-white'
                : 'text-neutral-500 hover:text-neutral-800 dark:text-neutral-400 dark:hover:text-neutral-200'
            }`}
          >
            {opt.icon && <span className="size-3.5 [&>svg]:size-3.5">{opt.icon}</span>}
            <span>{opt.label}</span>
          </button>
        )
      })}
    </div>
  )
}

export function TextInput({
  value,
  onValueChange,
  start,
  size = 'md',
  className = '',
  ...rest
}: Omit<InputHTMLAttributes<HTMLInputElement>, 'size' | 'onChange'> & {
  value: string
  onValueChange: (val: string) => void
  start?: ReactNode
  size?: 'sm' | 'md'
}) {
  const hCls = size === 'sm' ? 'h-8 text-xs' : 'h-9 text-xs'
  return (
    <div
      className={`flex items-center gap-2 rounded-lg border border-neutral-200/90 bg-white px-2.5 transition-colors focus-within:border-neutral-400 dark:border-white/10 dark:bg-white/[0.04] dark:focus-within:border-white/25 ${hCls} ${className}`}
    >
      {start && <span className="shrink-0 text-neutral-400 [&>svg]:size-3.5">{start}</span>}
      <input
        value={value}
        onChange={(e) => onValueChange(e.target.value)}
        className="w-full min-w-0 bg-transparent text-inherit outline-none placeholder:text-neutral-400 dark:placeholder:text-neutral-500"
        {...rest}
      />
    </div>
  )
}

export function ToggleSwitch({
  label,
  description,
  checked,
  onChange,
}: {
  label: string
  description?: string
  checked: boolean
  onChange: (checked: boolean) => void
}) {
  return (
    <div className="flex items-center justify-between gap-3">
      <div className="min-w-0">
        <p className="text-sm font-medium">{label}</p>
        {description && (
          <p className="text-xs text-neutral-500 dark:text-neutral-400">{description}</p>
        )}
      </div>
      <button
        type="button"
        role="switch"
        aria-checked={checked}
        onClick={() => onChange(!checked)}
        className={`relative inline-flex h-5 w-9 shrink-0 cursor-pointer items-center rounded-full transition-colors ${
          checked ? 'bg-emerald-600' : 'bg-neutral-300 dark:bg-neutral-700'
        }`}
      >
        <span
          className={`inline-block size-3.5 rounded-full bg-white shadow-xs transition-transform ${
            checked ? 'translate-x-4.5' : 'translate-x-1'
          }`}
        />
      </button>
    </div>
  )
}

type ToastTone = 'neutral' | 'success' | 'error' | 'warning' | 'info'

interface ToastOptions {
  description?: string
}

interface ToastItem {
  id: number
  tone: ToastTone
  title: string
  description?: string
}

type ToastListener = (item: ToastItem) => void
const listeners = new Set<ToastListener>()
let nextToastId = 1

function pushToast(tone: ToastTone, title: string, opts?: ToastOptions) {
  const item: ToastItem = {
    id: nextToastId++,
    tone,
    title,
    description: opts?.description,
  }
  listeners.forEach((fn) => fn(item))
}

interface ToastFn {
  (title: string, opts?: ToastOptions): void
  success: (title: string, opts?: ToastOptions) => void
  error: (title: string, opts?: ToastOptions) => void
  warning: (title: string, opts?: ToastOptions) => void
  info: (title: string, opts?: ToastOptions) => void
}

export const toast: ToastFn = Object.assign(
  (title: string, opts?: ToastOptions) => pushToast('neutral', title, opts),
  {
    success: (title: string, opts?: ToastOptions) => pushToast('success', title, opts),
    error: (title: string, opts?: ToastOptions) => pushToast('error', title, opts),
    warning: (title: string, opts?: ToastOptions) => pushToast('warning', title, opts),
    info: (title: string, opts?: ToastOptions) => pushToast('info', title, opts),
  },
)

export function ToastHost() {
  const [items, setItems] = useState<ToastItem[]>([])

  useEffect(() => {
    const onItem: ToastListener = (item) => {
      setItems((prev) => [...prev.slice(-2), item])
      window.setTimeout(() => {
        setItems((prev) => prev.filter((x) => x.id !== item.id))
      }, 2800)
    }
    listeners.add(onItem)
    return () => {
      listeners.delete(onItem)
    }
  }, [])

  if (items.length === 0) return null

  return (
    <div className="pointer-events-none fixed right-3 bottom-3 z-50 flex max-w-xs flex-col gap-1.5">
      {items.map((item) => {
        const dotCls =
          item.tone === 'success'
            ? 'bg-emerald-500'
            : item.tone === 'error'
              ? 'bg-rose-500'
              : item.tone === 'warning'
                ? 'bg-amber-500'
                : 'bg-neutral-400'
        return (
          <div
            key={item.id}
            className="pointer-events-auto flex items-start gap-2 rounded-lg border border-neutral-200 bg-white px-3 py-2 text-xs text-neutral-900 shadow-md dark:border-white/12 dark:bg-[#1a1a1e] dark:text-neutral-100"
          >
            <span className={`mt-1 size-1.5 shrink-0 rounded-full ${dotCls}`} />
            <div className="min-w-0">
              <p className="font-medium">{item.title}</p>
              {item.description && (
                <p className="mt-0.5 truncate text-[11px] text-neutral-500 dark:text-neutral-400">
                  {item.description}
                </p>
              )}
            </div>
          </div>
        )
      })}
    </div>
  )
}
