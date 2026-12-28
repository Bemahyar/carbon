interface FlagIconProps {
  code?: string
  className?: string
}

function renderFlagSvg(cc: string) {
  switch (cc) {
    case 'DE':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="8" y="0" fill="#18181b" />
          <rect width="24" height="8" y="8" fill="#dc2626" />
          <rect width="24" height="8" y="16" fill="#facc15" />
        </svg>
      )
    case 'NL':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="8" y="0" fill="#b91c1c" />
          <rect width="24" height="8" y="8" fill="#ffffff" />
          <rect width="24" height="8" y="16" fill="#1d4ed8" />
        </svg>
      )
    case 'FR':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="8" height="24" x="0" fill="#1d4ed8" />
          <rect width="8" height="24" x="8" fill="#ffffff" />
          <rect width="8" height="24" x="16" fill="#dc2626" />
        </svg>
      )
    case 'IT':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="8" height="24" x="0" fill="#15803d" />
          <rect width="8" height="24" x="8" fill="#ffffff" />
          <rect width="8" height="24" x="16" fill="#dc2626" />
        </svg>
      )
    case 'BE':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="8" height="24" x="0" fill="#18181b" />
          <rect width="8" height="24" x="8" fill="#facc15" />
          <rect width="8" height="24" x="16" fill="#dc2626" />
        </svg>
      )
    case 'IE':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="8" height="24" x="0" fill="#16a34a" />
          <rect width="8" height="24" x="8" fill="#ffffff" />
          <rect width="8" height="24" x="16" fill="#f97316" />
        </svg>
      )
    case 'RO':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="8" height="24" x="0" fill="#1e3a8a" />
          <rect width="8" height="24" x="8" fill="#facc15" />
          <rect width="8" height="24" x="16" fill="#dc2626" />
        </svg>
      )
    case 'RU':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="8" y="0" fill="#ffffff" />
          <rect width="24" height="8" y="8" fill="#2563eb" />
          <rect width="24" height="8" y="16" fill="#dc2626" />
        </svg>
      )
    case 'PL':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="12" y="0" fill="#ffffff" />
          <rect width="24" height="12" y="12" fill="#dc2626" />
        </svg>
      )
    case 'UA':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="12" y="0" fill="#2563eb" />
          <rect width="24" height="12" y="12" fill="#facc15" />
        </svg>
      )
    case 'AT':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="8" y="0" fill="#dc2626" />
          <rect width="24" height="8" y="8" fill="#ffffff" />
          <rect width="24" height="8" y="16" fill="#dc2626" />
        </svg>
      )
    case 'BG':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="8" y="0" fill="#ffffff" />
          <rect width="24" height="8" y="8" fill="#15803d" />
          <rect width="24" height="8" y="16" fill="#dc2626" />
        </svg>
      )
    case 'ES':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="6" y="0" fill="#b91c1c" />
          <rect width="24" height="12" y="6" fill="#facc15" />
          <rect width="24" height="6" y="18" fill="#b91c1c" />
        </svg>
      )
    case 'SE':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#0284c7" />
          <rect x="7" y="0" width="4" height="24" fill="#facc15" />
          <rect x="0" y="10" width="24" height="4" fill="#facc15" />
        </svg>
      )
    case 'FI':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#ffffff" />
          <rect x="7" y="0" width="4" height="24" fill="#1d4ed8" />
          <rect x="0" y="10" width="24" height="4" fill="#1d4ed8" />
        </svg>
      )
    case 'NO':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#dc2626" />
          <rect x="6" y="0" width="6" height="24" fill="#ffffff" />
          <rect x="0" y="9" width="24" height="6" fill="#ffffff" />
          <rect x="7.5" y="0" width="3" height="24" fill="#1e3a8a" />
          <rect x="0" y="10.5" width="24" height="3" fill="#1e3a8a" />
        </svg>
      )
    case 'DK':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#dc2626" />
          <rect x="7" y="0" width="3.5" height="24" fill="#ffffff" />
          <rect x="0" y="10.25" width="24" height="3.5" fill="#ffffff" />
        </svg>
      )
    case 'CH':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#dc2626" />
          <rect x="10" y="5.5" width="4" height="13" rx="0.6" fill="#ffffff" />
          <rect x="5.5" y="10" width="13" height="4" rx="0.6" fill="#ffffff" />
        </svg>
      )
    case 'TR':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#dc2626" />
          <circle cx="10.5" cy="12" r="5" fill="#ffffff" />
          <circle cx="12" cy="12" r="4" fill="#dc2626" />
          <polygon
            points="16.2,9.8 16.9,11.4 18.6,11.5 17.3,12.6 17.7,14.2 16.2,13.3 14.8,14.2 15.2,12.6 13.9,11.5 15.6,11.4"
            fill="#ffffff"
          />
        </svg>
      )
    case 'JP':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#ffffff" />
          <circle cx="12" cy="12" r="5.5" fill="#dc2626" />
        </svg>
      )
    case 'US':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#ffffff" />
          <rect y="0" width="24" height="2.4" fill="#dc2626" />
          <rect y="4.8" width="24" height="2.4" fill="#dc2626" />
          <rect y="9.6" width="24" height="2.4" fill="#dc2626" />
          <rect y="14.4" width="24" height="2.4" fill="#dc2626" />
          <rect y="19.2" width="24" height="2.4" fill="#dc2626" />
          <rect width="12.5" height="12.5" fill="#1e3a8a" />
          <circle cx="4" cy="4" r="0.9" fill="#ffffff" />
          <circle cx="8.5" cy="4" r="0.9" fill="#ffffff" />
          <circle cx="6.2" cy="6.5" r="0.9" fill="#ffffff" />
          <circle cx="4" cy="9" r="0.9" fill="#ffffff" />
          <circle cx="8.5" cy="9" r="0.9" fill="#ffffff" />
        </svg>
      )
    case 'GB':
    case 'UK':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#1e3a8a" />
          <path d="M0 0L24 24M24 0L0 24" stroke="#ffffff" strokeWidth="4.2" />
          <path d="M0 0L24 24M24 0L0 24" stroke="#dc2626" strokeWidth="1.8" />
          <path d="M12 0V24M0 12H24" stroke="#ffffff" strokeWidth="6" />
          <path d="M12 0V24M0 12H24" stroke="#dc2626" strokeWidth="3.2" />
        </svg>
      )
    case 'CA':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="6.5" height="24" x="0" fill="#dc2626" />
          <rect width="11" height="24" x="6.5" fill="#ffffff" />
          <rect width="6.5" height="24" x="17.5" fill="#dc2626" />
          <path
            d="M12 6.8l1.2 2.4 2.1-.6-.8 2.4 1.6.9-1.8 1.2.4 1.8-2.1-.4V17h-1.2v-2.5l-2.1.4.4-1.8-1.8-1.2 1.6-.9-.8-2.4 2.1.6z"
            fill="#dc2626"
          />
        </svg>
      )
    case 'IR':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="8" y="0" fill="#16a34a" />
          <rect width="24" height="8" y="8" fill="#ffffff" />
          <rect width="24" height="8" y="16" fill="#dc2626" />
          <circle cx="12" cy="12" r="2" fill="#dc2626" />
        </svg>
      )
    case 'AE':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="8" y="0" fill="#15803d" />
          <rect width="24" height="8" y="8" fill="#ffffff" />
          <rect width="24" height="8" y="16" fill="#18181b" />
          <rect width="7" height="24" x="0" fill="#dc2626" />
        </svg>
      )
    case 'SG':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="12" y="0" fill="#dc2626" />
          <rect width="24" height="12" y="12" fill="#ffffff" />
          <circle cx="8.5" cy="6.5" r="3.4" fill="#ffffff" />
          <circle cx="9.8" cy="6.5" r="2.8" fill="#dc2626" />
        </svg>
      )
    case 'HK':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#dc2626" />
          <circle cx="12" cy="12" r="4.2" fill="#ffffff" />
          <circle cx="12" cy="12" r="1.8" fill="#dc2626" />
        </svg>
      )
    case 'AL':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#dc2626" />
          <path
            d="M12 6.5c-1.4 0-2.5 1-2.5 2.4 0 .9.5 1.7 1.2 2.1L8 14.5l2.4-.5L12 17.5l1.6-3.5 2.4.5-2.7-3.5c.7-.4 1.2-1.2 1.2-2.1 0-1.4-1.1-2.4-2.5-2.4z"
            fill="#18181b"
          />
        </svg>
      )
    case 'CZ':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="12" y="0" fill="#ffffff" />
          <rect width="24" height="12" y="12" fill="#dc2626" />
          <polygon points="0,0 12,12 0,24" fill="#1d4ed8" />
        </svg>
      )
    case 'AU':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#1e3a8a" />
          <path d="M0 0H12V12H0Z" fill="#1e3a8a" />
          <path d="M6 0V12M0 6H12" stroke="#ffffff" strokeWidth="2.8" />
          <path d="M6 0V12M0 6H12" stroke="#dc2626" strokeWidth="1.4" />
          <circle cx="17.5" cy="8" r="1.2" fill="#ffffff" />
          <circle cx="18" cy="15.5" r="1.4" fill="#ffffff" />
          <circle cx="8" cy="17.5" r="1.6" fill="#ffffff" />
        </svg>
      )
    case 'KR':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#ffffff" />
          <path d="M12 6.5a5.5 5.5 0 0 1 0 11z" fill="#dc2626" />
          <path d="M12 6.5a5.5 5.5 0 0 0 0 11z" fill="#1d4ed8" />
        </svg>
      )
    case 'IN':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="8" y="0" fill="#f97316" />
          <rect width="24" height="8" y="8" fill="#ffffff" />
          <rect width="24" height="8" y="16" fill="#15803d" />
          <circle cx="12" cy="12" r="2.2" fill="none" stroke="#1e3a8a" strokeWidth="1.2" />
        </svg>
      )
    case 'BR':
      return (
        <svg viewBox="0 0 24 24" className="size-full">
          <rect width="24" height="24" fill="#16a34a" />
          <polygon points="12,4 21,12 12,20 3,12" fill="#facc15" />
          <circle cx="12" cy="12" r="3.6" fill="#1d4ed8" />
        </svg>
      )
    default:
      return null
  }
}

export function FlagIcon({ code, className = 'size-6' }: FlagIconProps) {
  const cc = (code || '').trim().toUpperCase()
  const svg = renderFlagSvg(cc)

  return (
    <span
      className={`inline-flex shrink-0 items-center justify-center overflow-hidden rounded-full ring-1 ring-black/10 dark:ring-white/15 ${
        svg ? 'bg-transparent' : 'bg-neutral-500/15 text-neutral-600 dark:text-neutral-300'
      } ${className}`}
    >
      {svg ?? (
        <span className="font-mono text-[9px] leading-none font-bold tracking-tight">
          {cc && cc !== 'XX' ? cc.slice(0, 2) : 'GL'}
        </span>
      )}
    </span>
  )
}
