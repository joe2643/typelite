import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { invoke } from '@tauri-apps/api/core'
import { X } from 'lucide-react'
import type { CopyOffer } from '../stores/appStore'
import { targetLanguageLabel } from '../lib/constants'

export function SelectionTranslation({
  offer,
  onError,
}: {
  offer: CopyOffer
  onError: (message: string) => void
}) {
  const { t } = useTranslation()
  const [busy, setBusy] = useState(false)
  async function resolve(apply: boolean) {
    if (busy) return
    setBusy(true)
    try {
      await invoke('resolve_translation_preview', {
        id: offer.selectionSession,
        apply,
      })
    } catch {
      onError(t('translate.selectionChanged'))
    } finally {
      setBusy(false)
    }
  }
  return (
    <section
      className="pill-translation-review"
      aria-label={t('translate.apply')}
      onPointerDown={(e) => e.stopPropagation()}
      onPointerUp={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.preventDefault()}
    >
      <div className="pill-translation-comparison">
        {offer.sourceText && (
          <>
            <span className="pill-lang pill-translation-original">{t('translate.original')}</span>
            <p className="pill-translation-text pill-translation-original">{offer.sourceText}</p>
          </>
        )}
        <span className="pill-lang">{targetLanguageLabel(offer.targetLang ?? '', t)}</span>
        <p className="pill-translation-text" lang={offer.targetLang ?? undefined}>
          {offer.text}
        </p>
      </div>
      <div className="flex shrink-0 items-center gap-1">
        <button
          type="button"
          disabled={busy}
          aria-label={t('common.cancel')}
          title={t('capsule.cancelHint')}
          className="shrink-0 rounded-full border-none bg-transparent p-1 text-white/70 transition-colors hover:bg-white/15 hover:text-white"
          onClick={() => void resolve(false)}
        >
          <X size={12} aria-hidden="true" />
        </button>
        <button
          className="pill-copy-button"
          type="button"
          disabled={busy}
          onClick={() => void resolve(true)}
        >
          {t('translate.apply')}
        </button>
      </div>
    </section>
  )
}
