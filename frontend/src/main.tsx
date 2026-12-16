import React from 'react';
import ReactDOM from 'react-dom/client';
import { App } from './App';
import { I18nProvider, applyCachedLocale } from './i18n';
import './index.css';
import { applyCachedAppearance } from './utils/appearance';

applyCachedAppearance();
applyCachedLocale();

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <I18nProvider>
      <App />
    </I18nProvider>
  </React.StrictMode>,
);
