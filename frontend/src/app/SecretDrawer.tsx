/** Drawer for adding a secret to the vault. Owns its form state; fields reset each time it opens. */
import React from 'react';
import { api } from '../api';
import { Button, FieldLabel, inputClass, SlideDrawer } from '../components/UiPrimitives';
import { useI18n } from '../i18n';

export function SecretDrawer({
  open,
  onClose,
  onToast,
}: {
  open: boolean;
  onClose: () => void;
  onToast: (msg: string, tone?: 'ok' | 'error') => void;
}) {
  const { t } = useI18n();
  const [secretKey, setSecretKey] = React.useState('');
  const [secretLabel, setSecretLabel] = React.useState('');
  const [secretValue, setSecretValue] = React.useState('');
  const [secretKeyError, setSecretKeyError] = React.useState('');
  const [secretValueError, setSecretValueError] = React.useState('');

  // Reset during render (not in an effect) so the drawer never shows the previous entry.
  const [wasOpen, setWasOpen] = React.useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) {
      setSecretKey('');
      setSecretLabel('');
      setSecretValue('');
      setSecretKeyError('');
      setSecretValueError('');
    }
  }

  async function handleSaveSecret(e: React.FormEvent) {
    e.preventDefault();
    const cleanKey = secretKey.trim();
    let hasErr = false;
    if (!cleanKey) {
      setSecretKeyError(t('secretDrawer.keyRequired'));
      hasErr = true;
    } else if (!/^[A-Za-z0-9_.:-]+$/.test(cleanKey)) {
      setSecretKeyError(t('secretDrawer.keyInvalid'));
      hasErr = true;
    } else {
      setSecretKeyError('');
    }

    if (!secretValue) {
      setSecretValueError(t('secretDrawer.valueRequired'));
      hasErr = true;
    } else {
      setSecretValueError('');
    }
    if (hasErr) return;

    try {
      const saved = await api.saveSecret({
        key: cleanKey,
        label: secretLabel,
        value: secretValue,
      });
      onClose();
      onToast(
        saved.backend === 'os-keyring'
          ? t('app.secretSavedKeyring')
          : t('app.secretSavedFallback'),
      );
    } catch (err) {
      onToast(err instanceof Error ? err.message : t('app.secretSaveFailed'), 'error');
    }
  }

  return (
    <SlideDrawer
      open={open}
      title={t('secretDrawer.title')}
      subtitle={t('secretDrawer.subtitle')}
      onClose={onClose}
    >
      <form noValidate onSubmit={handleSaveSecret} className="space-y-4">
        <FieldLabel label={t('secretDrawer.keyLabel')} hint={t('secretDrawer.keyHint')} error={secretKeyError}>
          <input
            required
            autoFocus
            value={secretKey}
            onChange={(e) => {
              setSecretKey(e.target.value);
              if (secretKeyError) setSecretKeyError('');
            }}
            placeholder={t('secretDrawer.keyPlaceholder')}
            className={`${inputClass} font-mono-code`}
          />
        </FieldLabel>

        <FieldLabel label={t('secretDrawer.labelField')} hint={t('common.optional')}>
          <input
            value={secretLabel}
            onChange={(e) => setSecretLabel(e.target.value)}
            placeholder={t('secretDrawer.labelPlaceholder')}
            className={inputClass}
          />
        </FieldLabel>

        <FieldLabel label={t('secretDrawer.valueLabel')} hint={t('secretDrawer.valueHint')} error={secretValueError}>
          <input
            required
            type="password"
            value={secretValue}
            onChange={(e) => {
              setSecretValue(e.target.value);
              if (secretValueError) setSecretValueError('');
            }}
            placeholder="••••••••"
            className={`${inputClass} font-mono-code`}
          />
        </FieldLabel>

        <div className="flex justify-end gap-2 border-t border-[var(--ds-hairline)] pt-4">
          <Button type="button" variant="secondary" onClick={onClose}>
            {t('common.cancel')}
          </Button>
          <Button type="submit" variant="primary">
            {t('secretDrawer.submit')}
          </Button>
        </div>
      </form>
    </SlideDrawer>
  );
}
