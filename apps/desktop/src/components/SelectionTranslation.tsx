import { useState } from 'react'
import { useTranslation } from 'react-i18next'
import { invoke } from '@tauri-apps/api/core'
import type { CopyOffer } from '../stores/appStore'
import { targetLanguageLabel } from '../lib/constants'

export function SelectionTranslation({
  offer,
  onError,
  prepareApply,
}: {
  offer: CopyOffer
  onError: (message: string) => void
  prepareApply?: () => boolean
}) {
  const { t } = useTranslation()
  const [busy, setBusy] = useState(false)
  async function resolve(apply: boolean) {
    if (busy) return
    setBusy(true)
    try {
      const valid = !apply || !prepareApply || prepareApply()
      await invoke('resolve_translation_preview', {
        id: offer.selectionSession,
        apply: apply && valid,
      })
      if (!valid) onError(t('translate.selectionChanged'))
    } catch {
      onError(t('translate.selectionChanged'))
    } finally {
      setBusy(false)
    }
  }
  return (
    <section
      className="relative z-10 flex h-full min-h-0 w-full flex-col gap-2 px-4 py-2 text-[13px]"
      aria-label={t('translate.apply')}
      onPointerDown={(e) => e.stopPropagation()}
      onPointerUp={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.preventDefault()}
    >
      <b>{targetLanguageLabel(offer.targetLang ?? '', t)}</b>
      <p className="m-0 min-h-0 flex-1 overflow-auto whitespace-pre-wrap">{offer.text}</p>
      <div className="flex justify-end gap-3">
        <button type="button" disabled={busy} onClick={() => void resolve(false)}>
          {t('common.cancel')}
        </button>
        <button
          type="button"
          className="font-bold"
          disabled={busy}
          onClick={() => void resolve(true)}
        >
          {t('translate.apply')}
        </button>
      </div>
    </section>
  )
}
