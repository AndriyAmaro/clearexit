import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import './index.css';
import { App } from './App';

const fonts = document.querySelector<HTMLLinkElement>('#fonts')!;
const showFonts = () => { fonts.media = 'all'; };
if (fonts.sheet) showFonts();
else fonts.addEventListener('load', showFonts);

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
