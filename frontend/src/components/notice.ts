export type NoticeKind = 'info' | 'success' | 'warning' | 'error';

let noticeSlot: HTMLElement | null = null;
let activeTimer: number | null = null;

export function initNotice(container: HTMLElement): void {
  noticeSlot = container;
}

export function clearNotice(): void {
  if (activeTimer !== null) {
    window.clearTimeout(activeTimer);
    activeTimer = null;
  }
  if (noticeSlot) noticeSlot.replaceChildren();
}

export function showNotice(
  kind: NoticeKind,
  message: string,
  options: { details?: string[]; sticky?: boolean } = {},
): void {
  if (!noticeSlot) return;
  clearNotice();

  const notice = document.createElement('div');
  notice.className = `notice notice-${kind}`;
  notice.setAttribute('role', kind === 'error' ? 'alert' : 'status');

  const text = document.createElement('div');
  text.className = 'notice-content';
  const messageEl = document.createElement('p');
  messageEl.className = 'notice-message';
  messageEl.textContent = message;
  text.append(messageEl);

  if (options.details && options.details.length > 0) {
    const list = document.createElement('ul');
    list.className = 'notice-details';
    for (const detail of options.details) {
      const li = document.createElement('li');
      li.textContent = detail;
      list.append(li);
    }
    text.append(list);
  }

  const dismiss = document.createElement('button');
  dismiss.type = 'button';
  dismiss.className = 'notice-dismiss';
  dismiss.setAttribute('aria-label', 'Dismiss notification');
  dismiss.textContent = '×';
  dismiss.addEventListener('click', clearNotice);

  notice.append(text, dismiss);
  noticeSlot.append(notice);

  const autoDismiss = (kind === 'success' || kind === 'info') && !options.sticky;
  if (autoDismiss) {
    activeTimer = window.setTimeout(() => clearNotice(), 6000);
  }
}
