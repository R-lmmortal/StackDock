import { useEffect, useState } from 'react';
import { createPortal } from 'react-dom';
import { useI18n } from '../i18n';
import { Button, SlideDrawer } from './UiPrimitives';

export function LicenseNotices() {
  const { t } = useI18n();
  const [open, setOpen] = useState(false);
  const [text, setText] = useState<string | null>(null);
  useEffect(() => {
    if (!open) return;
    const controller = new AbortController();
    fetch('/THIRD_PARTY_NOTICES.txt', { signal: controller.signal })
      .then(response => response.text())
      .then(body => setText(body.startsWith('StackDock —') ? body : ''))
      .catch(() => {
        if (!controller.signal.aborted) setText('');
      });
    return () => controller.abort();
  }, [open]);

  const title = t('settings.licenses');
  return (
    <>
      <Button size="xs" variant="ghost" onClick={() => { setText(null); setOpen(true); }}>
        {title}
      </Button>
      {createPortal(
        <SlideDrawer open={open} title={title} onClose={() => setOpen(false)} widthClass="max-w-[720px]">
          <pre className="selectable whitespace-pre-wrap break-words font-mono-code text-xs leading-relaxed">
            {text === null ? t('common.loading') : text || t('settings.licensesError')}
          </pre>
        </SlideDrawer>,
        document.body,
      )}
    </>
  );
}
