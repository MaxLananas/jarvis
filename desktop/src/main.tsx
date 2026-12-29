import React from 'react';
import ReactDOM from 'react-dom/client';
import '@xyflow/react/dist/style.css';
import './styles.css';
import './theme-featurebase.css';
import './corbel.css';
import '@fontsource/urbanist/400.css';
import '@fontsource/urbanist/500.css';
import '@fontsource/urbanist/600.css';
import '@fontsource/urbanist/700.css';
import '@fontsource/urbanist/800.css';
import App from './App';
import Capture from './components/Capture';

const label = (() => {
  try {
    return new URLSearchParams(window.location.search).get('window') ?? 'main';
  } catch {
    return 'main';
  }
})();

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>{label === 'capture' ? <Capture /> : <App />}</React.StrictMode>,
);
