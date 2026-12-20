import './styles/tokens.css';
import './styles/layout.css';
import './styles/components.css';
import './styles/pages.css';

import { mountCredentialBanner } from './components/credential-banner';
import { createNav } from './components/nav';
import { initNotice } from './components/notice';
import { events } from './realtime/events';
import { startWebSocket } from './realtime/ws';
import { startRouter } from './router';
import { refreshDevices, removeDevice, upsertDevice } from './state/devices';

const app = document.querySelector<HTMLDivElement>('#app');
if (!app) {
  throw new Error('Missing #app element');
}
app.classList.add('app-shell');

const nav = createNav();

const mainArea = document.createElement('div');
mainArea.className = 'main-area';

const bannerArea = document.createElement('div');
bannerArea.className = 'global-banners';

const noticeSlot = document.createElement('div');
noticeSlot.className = 'notice-slot';
const credentialSlot = document.createElement('div');
credentialSlot.className = 'credential-slot';
bannerArea.append(noticeSlot, credentialSlot);

const pageContainer = document.createElement('main');
pageContainer.className = 'page-container';
pageContainer.id = 'main-content';

mainArea.append(bannerArea, pageContainer);
app.append(nav.element, mainArea);

initNotice(noticeSlot);
mountCredentialBanner(credentialSlot);

events.on('ws_connection', (connected) => {
  nav.setConnected(connected);
});
events.on('device_status', (device) => {
  upsertDevice(device);
});
events.on('device_deleted', (data) => {
  removeDevice(data.device_id);
});
events.on('resync', () => {
  refreshDevices(true).catch(() => undefined);
});

startRouter(pageContainer, (segment) => {
  nav.setActive(segment);
});
startWebSocket();
