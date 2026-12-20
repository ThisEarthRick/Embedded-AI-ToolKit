let slot: HTMLElement | null = null;

export function mountCredentialBanner(container: HTMLElement): void {
  slot = container;
}

export function clearCredential(): void {
  slot?.replaceChildren();
}

export function showCredential(deviceId: string, credential: string): void {
  if (!slot) return;
  slot.replaceChildren();

  const notice = document.createElement('div');
  notice.className = 'notice notice-warning credential-notice';
  notice.setAttribute('role', 'status');

  const content = document.createElement('div');
  content.className = 'notice-content';

  const title = document.createElement('p');
  title.className = 'notice-message';
  title.textContent = `Device "${deviceId}" registered. Copy this credential now.`;

  const warning = document.createElement('p');
  warning.className = 'credential-warning';
  warning.textContent =
    'This credential is shown only once and cannot be retrieved again. If you lose it, delete and re-register the device.';

  const row = document.createElement('div');
  row.className = 'credential-row';
  const code = document.createElement('code');
  code.className = 'credential-value';
  code.textContent = credential;

  const copyButton = document.createElement('button');
  copyButton.type = 'button';
  copyButton.className = 'button button-secondary';
  copyButton.textContent = 'Copy';
  copyButton.addEventListener('click', () => {
    const markCopied = () => {
      copyButton.textContent = 'Copied';
      window.setTimeout(() => {
        copyButton.textContent = 'Copy';
      }, 2000);
    };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(credential).then(markCopied).catch(() => undefined);
    } else {
      const range = document.createRange();
      range.selectNodeContents(code);
      const selection = window.getSelection();
      selection?.removeAllRanges();
      selection?.addRange(range);
    }
  });
  row.append(code, copyButton);

  content.append(title, warning, row);

  const dismiss = document.createElement('button');
  dismiss.type = 'button';
  dismiss.className = 'notice-dismiss';
  dismiss.setAttribute('aria-label', 'Dismiss credential notice');
  dismiss.textContent = '×';
  dismiss.addEventListener('click', clearCredential);

  notice.append(content, dismiss);
  slot.append(notice);
}
