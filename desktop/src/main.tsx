import React from 'react';
import ReactDOM from 'react-dom/client';
import '@xyflow/react/dist/style.css';
import './styles.css';
import './theme-featurebase.css';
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
