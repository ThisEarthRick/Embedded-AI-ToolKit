interface NavLink {
  href: string;
  label: string;
  segment: string;
}

const LINKS: NavLink[] = [
  { href: '#/', label: 'Overview', segment: '' },
  { href: '#/devices', label: 'Devices', segment: 'devices' },
  { href: '#/telemetry', label: 'Telemetry', segment: 'telemetry' },
  { href: '#/ai', label: 'AI / Anomalies', segment: 'ai' },
  { href: '#/settings', label: 'Settings', segment: 'settings' },
];

export interface NavHandle {
  element: HTMLElement;
  setActive: (segment: string) => void;
  setConnected: (connected: boolean) => void;
}

export function createNav(): NavHandle {
  const nav = document.createElement('aside');
  nav.className = 'sidebar';

  const brand = document.createElement('div');
  brand.className = 'brand';
  const brandMark = document.createElement('span');
  brandMark.className = 'brand-mark';
  brandMark.textContent = 'EAI';
  const brandText = document.createElement('div');
  const brandTitle = document.createElement('div');
  brandTitle.className = 'brand-title';
  brandTitle.textContent = 'Embedded AI Toolkit';
  const brandSubtitle = document.createElement('div');
  brandSubtitle.className = 'brand-subtitle';
  brandSubtitle.textContent = 'Edge monitoring MVP';
  brandText.append(brandTitle, brandSubtitle);
  brand.append(brandMark, brandText);

  const links = document.createElement('nav');
  links.className = 'nav-links';
  links.setAttribute('aria-label', 'Main navigation');
  const linkElements = new Map<string, HTMLAnchorElement>();
  for (const link of LINKS) {
    const anchor = document.createElement('a');
    anchor.className = 'nav-link';
    anchor.href = link.href;
    anchor.textContent = link.label;
    anchor.dataset.segment = link.segment;
    links.append(anchor);
    linkElements.set(link.segment, anchor);
  }

  const connection = document.createElement('div');
  connection.className = 'connection-status';
  const connectionDot = document.createElement('span');
  connectionDot.className = 'connection-dot';
  const connectionText = document.createElement('span');
  connectionText.textContent = 'Connecting…';
  connection.append(connectionDot, connectionText);

  nav.append(brand, links, connection);

  return {
    element: nav,
    setActive: (segment: string) => {
      for (const [key, anchor] of linkElements) {
        const active = key === segment;
        anchor.classList.toggle('active', active);
        if (active) anchor.setAttribute('aria-current', 'page');
        else anchor.removeAttribute('aria-current');
      }
    },
    setConnected: (connected: boolean) => {
      connection.classList.toggle('connected', connected);
      connection.classList.toggle('disconnected', !connected);
      connectionText.textContent = connected ? 'Live updates connected' : 'Live updates unavailable';
    },
  };
}
