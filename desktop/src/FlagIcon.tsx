export function FlagIcon({ code, className = 'h-4 w-6' }: { code: string; className?: string }) {
  const c = (code || 'GL').toUpperCase()

  const content = () => {
    switch (c) {
      case 'DE':
        return (
          <>
            <rect width="24" height="5.34" y="0" fill="#18181b" />
            <rect width="24" height="5.34" y="5.33" fill="#dc2626" />
            <rect width="24" height="5.34" y="10.66" fill="#facc15" />
          </>
        )
      case 'NL':
        return (
          <>
            <rect width="24" height="5.34" y="0" fill="#b91c1c" />
            <rect width="24" height="5.34" y="5.33" fill="#f8fafc" />
            <rect width="24" height="5.34" y="10.66" fill="#1d4ed8" />
          </>
        )
      case 'FR':
        return (
          <>
            <rect width="8" height="16" x="0" fill="#1e3a8a" />
            <rect width="8" height="16" x="8" fill="#f8fafc" />
            <rect width="8" height="16" x="16" fill="#dc2626" />
          </>
        )
      case 'IT':
        return (
          <>
            <rect width="8" height="16" x="0" fill="#16a34a" />
            <rect width="8" height="16" x="8" fill="#f8fafc" />
            <rect width="8" height="16" x="16" fill="#dc2626" />
          </>
        )
      case 'RU':
        return (
          <>
            <rect width="24" height="5.34" y="0" fill="#f8fafc" />
            <rect width="24" height="5.34" y="5.33" fill="#2563eb" />
            <rect width="24" height="5.34" y="10.66" fill="#dc2626" />
          </>
        )
      case 'TR':
        return (
          <>
            <rect width="24" height="16" fill="#dc2626" />
            <circle cx="10" cy="8" r="4.2" fill="#ffffff" />
            <circle cx="11.2" cy="8" r="3.3" fill="#dc2626" />
            <circle cx="15" cy="8" r="1.4" fill="#ffffff" />
          </>
        )
      case 'US':
        return (
          <>
            <rect width="24" height="16" fill="#f8fafc" />
            <rect width="24" height="2.3" y="0" fill="#dc2626" />
            <rect width="24" height="2.3" y="4.6" fill="#dc2626" />
            <rect width="24" height="2.3" y="9.2" fill="#dc2626" />
            <rect width="24" height="2.3" y="13.7" fill="#dc2626" />
            <rect width="11" height="9" fill="#1e3a8a" />
          </>
        )
      case 'GB':
        return (
          <>
            <rect width="24" height="16" fill="#1e3a8a" />
            <path d="M0 0 L24 16 M24 0 L0 16" stroke="#ffffff" strokeWidth="2.8" />
            <path d="M12 0 V16 M0 8 H24" stroke="#ffffff" strokeWidth="4.6" />
            <path d="M12 0 V16 M0 8 H24" stroke="#dc2626" strokeWidth="2.6" />
          </>
        )
      case 'FI':
        return (
          <>
            <rect width="24" height="16" fill="#f8fafc" />
            <rect width="24" height="4" y="6" fill="#1d4ed8" />
            <rect width="4" height="16" x="7" fill="#1d4ed8" />
          </>
        )
      case 'SE':
        return (
          <>
            <rect width="24" height="16" fill="#1d4ed8" />
            <rect width="24" height="3.2" y="6.4" fill="#facc15" />
            <rect width="3.2" height="16" x="7" fill="#facc15" />
          </>
        )
      case 'CH':
        return (
          <>
            <rect width="24" height="16" fill="#dc2626" />
            <rect width="10" height="3.2" x="7" y="6.4" fill="#ffffff" />
            <rect width="3.2" height="10" x="10.4" y="3" fill="#ffffff" />
          </>
        )
      case 'AE':
        return (
          <>
            <rect width="24" height="5.34" y="0" fill="#16a34a" />
            <rect width="24" height="5.34" y="5.33" fill="#f8fafc" />
            <rect width="24" height="5.34" y="10.66" fill="#18181b" />
            <rect width="6.5" height="16" x="0" fill="#dc2626" />
          </>
        )
      case 'JP':
        return (
          <>
            <rect width="24" height="16" fill="#f8fafc" />
            <circle cx="12" cy="8" r="4.5" fill="#dc2626" />
          </>
        )
      case 'CA':
        return (
          <>
            <rect width="24" height="16" fill="#f8fafc" />
            <rect width="6" height="16" x="0" fill="#dc2626" />
            <rect width="6" height="16" x="18" fill="#dc2626" />
            <circle cx="12" cy="8" r="3" fill="#dc2626" />
          </>
        )
      case 'AT':
        return (
          <>
            <rect width="24" height="5.34" y="0" fill="#dc2626" />
            <rect width="24" height="5.34" y="5.33" fill="#f8fafc" />
            <rect width="24" height="5.34" y="10.66" fill="#dc2626" />
          </>
        )
      case 'PL':
        return (
          <>
            <rect width="24" height="8" y="0" fill="#f8fafc" />
            <rect width="24" height="8" y="8" fill="#dc2626" />
          </>
        )
      case 'UA':
        return (
          <>
            <rect width="24" height="8" y="0" fill="#2563eb" />
            <rect width="24" height="8" y="8" fill="#facc15" />
          </>
        )
      case 'IR':
        return (
          <>
            <rect width="24" height="5.34" y="0" fill="#16a34a" />
            <rect width="24" height="5.34" y="5.33" fill="#f8fafc" />
            <rect width="24" height="5.34" y="10.66" fill="#dc2626" />
            <circle cx="12" cy="8" r="1.8" fill="#dc2626" />
          </>
        )
      case 'SG':
        return (
          <>
            <rect width="24" height="8" y="0" fill="#dc2626" />
            <rect width="24" height="8" y="8" fill="#f8fafc" />
            <circle cx="5.5" cy="4" r="2.2" fill="#ffffff" />
            <circle cx="6.5" cy="4" r="1.8" fill="#dc2626" />
          </>
        )
      default:
        return (
          <>
            <rect width="24" height="16" fill="#27272a" />
            <text
              x="12"
              y="11"
              textAnchor="middle"
              fontSize="8.5"
              fontWeight="600"
              fill="#e4e4e7"
            >
              {c.slice(0, 2)}
            </text>
          </>
        )
    }
  }

  return (
    <svg
      viewBox="0 0 24 16"
      aria-hidden="true"
      className={`shrink-0 overflow-hidden rounded-[3px] ring-1 ring-black/15 dark:ring-white/15 ${className}`}
    >
      {content()}
    </svg>
  )
}
