import { mount as mountAnomalies } from './pages/anomalies';
import { mount as mountDeviceDetails } from './pages/device-details';
import { mount as mountDevices } from './pages/devices';
import { mount as mountOverview } from './pages/overview';
import { mount as mountSettings } from './pages/settings';
import { mount as mountTelemetry } from './pages/telemetry';

export type Unmount = () => void;
export type PageMount = (
  container: HTMLElement,
  params: Record<string, string>,
) => Promise<Unmount>;

interface RouteDefinition {
  pattern: string;
  segment: string;
  mount: PageMount;
}

const ROUTES: RouteDefinition[] = [
  { pattern: '/', segment: '', mount: mountOverview },
  { pattern: '/devices', segment: 'devices', mount: mountDevices },
  { pattern: '/devices/:id', segment: 'devices', mount: mountDeviceDetails },
  { pattern: '/telemetry', segment: 'telemetry', mount: mountTelemetry },
  { pattern: '/ai', segment: 'ai', mount: mountAnomalies },
  { pattern: '/settings', segment: 'settings', mount: mountSettings },
];

function parseHash(): { path: string } {
  const raw = window.location.hash.replace(/^#/, '');
  const path = raw.length > 0 ? raw : '/';
  return { path: path.startsWith('/') ? path : `/${path}` };
}

function matchRoute(path: string): { route: RouteDefinition; params: Record<string, string> } | null {
  const pathParts = path.split('/').filter((part) => part.length > 0);
  for (const route of ROUTES) {
    const patternParts = route.pattern.split('/').filter((part) => part.length > 0);
    if (patternParts.length !== pathParts.length) continue;
    const params: Record<string, string> = {};
    let matched = true;
    for (let i = 0; i < patternParts.length; i += 1) {
      const patternPart = patternParts[i]!;
      const pathPart = pathParts[i]!;
      if (patternPart.startsWith(':')) {
        params[patternPart.slice(1)] = decodeURIComponent(pathPart);
      } else if (patternPart !== pathPart) {
        matched = false;
        break;
      }
    }
    if (matched) return { route, params };
  }
  return null;
}

export function startRouter(
  container: HTMLElement,
  onRoute: (segment: string) => void,
): void {
  let currentUnmount: Unmount | null = null;
  let navigationId = 0;

  const renderNotFound = (path: string): Unmount => {
    const section = document.createElement('section');
    section.className = 'page';
    const title = document.createElement('h1');
    title.textContent = 'Page not found';
    const message = document.createElement('p');
    message.className = 'muted';
    message.textContent = `No page matches "${path}".`;
    const link = document.createElement('a');
    link.href = '#/';
    link.textContent = 'Go to Overview';
    section.append(title, message, link);
    container.replaceChildren(section);
    return () => section.remove();
  };

  const render = () => {
    navigationId += 1;
    const id = navigationId;
    if (currentUnmount) {
      try {
        currentUnmount();
      } catch (err) {
        console.error('Page unmount failed', err);
      }
      currentUnmount = null;
    }
    container.replaceChildren();

    const { path } = parseHash();
    const matched = matchRoute(path);
    if (!matched) {
      onRoute('__not_found__');
      currentUnmount = renderNotFound(path);
      return;
    }

    onRoute(matched.route.segment);
    matched.route
      .mount(container, matched.params)
      .then((unmount) => {
        if (id !== navigationId) {
          unmount();
          return;
        }
        currentUnmount = unmount;
      })
      .catch((err: unknown) => {
        if (id !== navigationId) return;
        console.error('Page mount failed', err);
        const section = document.createElement('section');
        section.className = 'page';
        const title = document.createElement('h1');
        title.textContent = 'Something went wrong';
        const message = document.createElement('p');
        message.className = 'muted';
        message.textContent = err instanceof Error ? err.message : 'Unexpected error while loading the page.';
        section.append(title, message);
        container.replaceChildren(section);
        currentUnmount = () => section.remove();
      });
  };

  window.addEventListener('hashchange', render);
  render();
}
