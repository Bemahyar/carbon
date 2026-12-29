import jsQR from 'jsqr'
import { useCallback, useEffect, useRef, useState } from 'react'

import { GlassButton, GlassTabs } from '@/components/liquid-glass'
import { CameraIcon, CancelIcon, ImageIcon, QrCodeIcon } from '@/Icons'

export async function decodeQrFromBlob(blob: Blob): Promise<string | null> {
  const url = URL.createObjectURL(blob)
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image()
      el.onload = () => resolve(el)
      el.onerror = () => reject(new Error('Invalid image'))
      el.src = url
    })
    const maxDim = 1400
    const scale = Math.min(1, maxDim / Math.max(img.width, img.height, 1))
    const w = Math.max(1, Math.round(img.width * scale))
    const h = Math.max(1, Math.round(img.height * scale))
    const canvas = document.createElement('canvas')
    canvas.width = w
    canvas.height = h
    const ctx = canvas.getContext('2d', { willReadFrequently: true })
    if (!ctx) return null
    ctx.drawImage(img, 0, 0, w, h)
    const data = ctx.getImageData(0, 0, w, h)
    const found = jsQR(data.data, data.width, data.height, {
      inversionAttempts: 'attemptBoth',
    })
    return found?.data?.trim() || null
  } finally {
    URL.revokeObjectURL(url)
  }
}

interface QrScannerModalProps {
  open: boolean
  isDark: boolean
  themeKey: string
  onClose: () => void
  onDetected: (value: string) => void
}

export function QrScannerModal({
  open,
  isDark,
  themeKey,
  onClose,
  onDetected,
}: QrScannerModalProps) {
  const [tab, setTab] = useState<'image' | 'camera'>('image')
  const [error, setError] = useState<string | null>(null)
  const [dragging, setDragging] = useState(false)
  const [cameraReady, setCameraReady] = useState(false)

  const fileInputRef = useRef<HTMLInputElement | null>(null)
  const videoRef = useRef<HTMLVideoElement | null>(null)
  const canvasRef = useRef<HTMLCanvasElement | null>(null)

  const handleImageBlob = useCallback(
    async (blob: Blob) => {
      setError(null)
      try {
        const result = await decodeQrFromBlob(blob)
        if (result) {
          onDetected(result)
          onClose()
        } else {
          setError('No QR code detected in this image. Try a clearer screenshot.')
        }
      } catch {
        setError('Could not read the selected image.')
      }
    },
    [onClose, onDetected],
  )

  useEffect(() => {
    if (!open) {
      setError(null)
      setDragging(false)
      setCameraReady(false)
      return
    }

    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === 'Escape') onClose()
    }
    const onPaste = (e: ClipboardEvent) => {
      const items = e.clipboardData?.items
      if (!items) return
      for (const item of Array.from(items)) {
        if (item.type.startsWith('image/')) {
          const blob = item.getAsFile()
          if (blob) {
            e.preventDefault()
            e.stopPropagation()
            void handleImageBlob(blob)
            return
          }
        }
      }
    }

    window.addEventListener('keydown', onKeyDown)
    window.addEventListener('paste', onPaste, true)
    return () => {
      window.removeEventListener('keydown', onKeyDown)
      window.removeEventListener('paste', onPaste, true)
    }
  }, [open, onClose, handleImageBlob])

  useEffect(() => {
    if (!open || tab !== 'camera') {
      setCameraReady(false)
      return
    }

    let cancelled = false
    let rafId = 0
    let stream: MediaStream | null = null

    const startCamera = async () => {
      setError(null)
      setCameraReady(false)
      if (!navigator.mediaDevices?.getUserMedia) {
        setError('Camera is not available on this device. Use Image / Screenshot tab instead.')
        return
      }
      try {
        stream = await navigator.mediaDevices.getUserMedia({
          video: { facingMode: 'environment' },
          audio: false,
        })
        if (cancelled) {
          stream.getTracks().forEach((t) => t.stop())
          return
        }
        const video = videoRef.current
        if (!video) return
        video.srcObject = stream
        await video.play()
        setCameraReady(true)

        const scanFrame = () => {
          if (cancelled) return
          const v = videoRef.current
          const c = canvasRef.current
          if (v && c && v.readyState >= 2 && v.videoWidth > 0) {
            c.width = v.videoWidth
            c.height = v.videoHeight
            const ctx = c.getContext('2d', { willReadFrequently: true })
            if (ctx) {
              ctx.drawImage(v, 0, 0, c.width, c.height)
              const imgData = ctx.getImageData(0, 0, c.width, c.height)
              const code = jsQR(imgData.data, imgData.width, imgData.height, {
                inversionAttempts: 'attemptBoth',
              })
              if (code?.data?.trim()) {
                cancelled = true
                stream?.getTracks().forEach((t) => t.stop())
                onDetected(code.data.trim())
                onClose()
                return
              }
            }
          }
          rafId = requestAnimationFrame(scanFrame)
        }
        rafId = requestAnimationFrame(scanFrame)
      } catch {
        if (!cancelled) {
          setError('Camera access denied or no camera found. Use Image / Screenshot tab.')
        }
      }
    }

    void startCamera()

    return () => {
      cancelled = true
      cancelAnimationFrame(rafId)
      stream?.getTracks().forEach((t) => t.stop())
    }
  }, [open, tab, onClose, onDetected])

  if (!open) return null

  const modalBg = isDark
    ? 'bg-[#121318]/88 border-white/[0.12] text-neutral-100 shadow-[0_24px_70px_rgba(0,0,0,0.65),inset_0_1px_0_rgba(255,255,255,0.14)]'
    : 'bg-white/88 border-black/[0.1] text-neutral-900 shadow-[0_24px_60px_rgba(0,0,0,0.16),inset_0_1px_0_rgba(255,255,255,0.95)]'

  const mutedText = isDark ? 'text-neutral-400' : 'text-neutral-500'

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="Scan QR Code"
      onClick={onClose}
      className="fixed inset-0 z-50 flex items-center justify-center bg-black/55 p-4 backdrop-blur-md"
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className={`relative flex w-full max-w-[390px] flex-col gap-3.5 overflow-hidden squircle squircle-modal border p-4 backdrop-blur-2xl backdrop-saturate-150 ${modalBg}`}
      >
        <span
          aria-hidden
          className="pointer-events-none absolute inset-x-8 top-0 h-px bg-gradient-to-r from-transparent via-white/35 to-transparent"
        />

        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <span className="flex size-8 items-center justify-center rounded-full bg-emerald-500/15 text-emerald-500">
              <QrCodeIcon className="size-4" />
            </span>
            <div>
              <p className="text-sm font-semibold">Import via QR Code</p>
              <p className={`text-[11px] ${mutedText}`}>Scan camera, pick file, or press Ctrl+V</p>
            </div>
          </div>

          <GlassButton
            key={`qr-close-${themeKey}`}
            size="sm"
            material="clear"
            pull={false}
            aria-label="Close QR scanner"
            onClick={onClose}
            style={{ width: 30, height: 30, borderRadius: 9999, padding: 0 }}
            className="flex shrink-0 items-center justify-center"
          >
            <CancelIcon className="size-3.5" />
          </GlassButton>
        </div>

        <div className="flex justify-center">
          <GlassTabs
            key={`qr-tabs-${themeKey}`}
            aria-label="QR input method"
            size="sm"
            value={tab}
            onValueChange={(v) => {
              setError(null)
              setTab(v as 'image' | 'camera')
            }}
            options={[
              { value: 'image', label: 'Image / Paste', icon: <ImageIcon /> },
              { value: 'camera', label: 'Camera', icon: <CameraIcon /> },
            ]}
          />
        </div>

        {tab === 'image' ? (
          <div
            onDragOver={(e) => {
              e.preventDefault()
              setDragging(true)
            }}
            onDragLeave={() => setDragging(false)}
            onDrop={(e) => {
              e.preventDefault()
              setDragging(false)
              const file = e.dataTransfer.files?.[0]
              if (file) void handleImageBlob(file)
            }}
            onClick={() => fileInputRef.current?.click()}
            className={`flex h-56 cursor-pointer flex-col items-center justify-center gap-2.5 squircle squircle-card border border-dashed px-5 text-center transition-colors ${
              dragging
                ? 'border-emerald-400 bg-emerald-500/10'
                : isDark
                  ? 'border-white/[0.16] bg-white/[0.03] hover:border-emerald-400/50 hover:bg-white/[0.05]'
                  : 'border-black/[0.15] bg-black/[0.02] hover:border-emerald-500/50 hover:bg-black/[0.04]'
            }`}
          >
            <input
              ref={fileInputRef}
              type="file"
              accept="image/*"
              className="hidden"
              onChange={(e) => {
                const file = e.target.files?.[0]
                if (file) void handleImageBlob(file)
                e.target.value = ''
              }}
            />
            <span className="flex size-12 items-center justify-center squircle squircle-inner bg-emerald-500/15 text-emerald-500">
              <ImageIcon className="size-6" />
            </span>
            <div className="space-y-1">
              <p className="text-xs font-semibold">Drop QR image or click to browse</p>
              <p className={`text-[11px] ${mutedText}`}>
                Or press <span className="font-mono font-semibold">Ctrl+V</span> to paste a QR
                screenshot directly
              </p>
            </div>
          </div>
        ) : (
          <div className="relative h-60 overflow-hidden squircle squircle-card border border-white/[0.12] bg-black">
            <video
              ref={videoRef}
              muted
              playsInline
              className="size-full object-cover"
            />
            <canvas ref={canvasRef} className="hidden" />
            {cameraReady && (
              <div className="pointer-events-none absolute inset-4 squircle squircle-inner border border-emerald-400/55">
                <div className="animate-qr-scan mx-2 h-0.5 rounded-full bg-gradient-to-r from-transparent via-emerald-400 to-transparent shadow-[0_0_12px_rgba(52,211,153,0.9)]" />
              </div>
            )}
            {!cameraReady && !error && (
              <div className="absolute inset-0 flex items-center justify-center text-xs text-neutral-300">
                Starting camera...
              </div>
            )}
          </div>
        )}

        {error && (
          <p className="squircle squircle-inner border border-rose-500/30 bg-rose-500/10 px-3 py-2 text-center text-xs text-rose-400">
            {error}
          </p>
        )}
      </div>
    </div>
  )
}
