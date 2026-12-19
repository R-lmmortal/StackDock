import React from 'react';
import ReactDOM from 'react-dom/client';
import { App } from './App';
import { isTauriRuntime } from './api';
import { I18nProvider, applyCachedLocale } from './i18n';
import './index.css';
import { applyCachedAppearance } from './utils/appearance';
import { IS_MAC } from './utils/platform';

if (IS_MAC && isTauriRuntime()) {
  document.documentElement.dataset.macos = 'true';
}

applyCachedAppearance();
applyCachedLocale();

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <I18nProvider>
      <App />
    </I18nProvider>
  </React.StrictMode>,
);
