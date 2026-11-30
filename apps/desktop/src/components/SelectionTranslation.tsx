import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { invoke } from '@tauri-apps/api/core'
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
      <div className="pill-translation-heading">
        <b>{targetLanguageLabel(offer.targetLang ?? '', t)}</b>
        <button
          className="pill-translation-action"
          type="button"
          disabled={busy}
          onClick={() => void resolve(false)}
        >
          {t('common.cancel')}
        </button>
        <button
          type="button"
          className="pill-translation-action pill-translation-apply"
          disabled={busy}
          onClick={() => void resolve(true)}
        >
          {t('translate.apply')}
        </button>
      </div>
      <p className="pill-translation-result">{offer.text}</p>
    </section>
  )
}
