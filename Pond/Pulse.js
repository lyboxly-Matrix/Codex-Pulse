// Installed just before start(). Keep the browser and wallpaper controls intact.
;(() => {
  const host = window.chrome?.webview;
  if (!host || wallpaper) return;

  Object.assign(icons, {
    back: '<path d="M20 12H4m7-7-7 7 7 7"/>',
    min: '<path d="M4 13h16"/>',
    maximize: '<rect x="5" y="5" width="14" height="14" rx="1"/>',
    restore: '<path d="M8 8V4h12v12h-4"/><rect x="4" y="8" width="12" height="12" rx="1"/>',
    close: '<path d="M5 5l14 14M19 5 5 19"/>'
  });

  function button(id, action) {
    const b = document.createElement('button');
    b.type = 'button';
    b.id = id;
    b.onclick = action;
    return b;
  }
  function back() {
    cancelGesture();
    host.postMessage('back');
  }
  nav.classList.add('pulse');
  nav.prepend(button('back', back));
  const caption = document.createElement('div');
  caption.className = 'window-buttons';
  caption.append(button('min', () => host.postMessage('min')), $('full'),
                 button('close', () => host.postMessage('close')));
  nav.append(caption);
  icon('back', 'back', '返回 Codex Pulse (Esc / Ctrl+K)');
  icon('min', 'min', '最小化');
  icon('close', 'close', '关闭窗口');
  $('back').setAttribute('aria-keyshortcuts', 'Escape Control+K');
  $('full').setAttribute('aria-keyshortcuts', 'F');
  pool.setAttribute('aria-label', pool.getAttribute('aria-label')
    .replace('F 全屏', 'Esc 返回，F 最大化或还原窗口'));

  // Only the host knows the actual state, including changes made via Win+Up.
  let maximized = false;
  function zoomIcon() {
    $('full').hidden = false;
    icon('full', maximized ? 'restore' : 'maximize', maximized ? '还原窗口 (F)' : '最大化 (F)');
  }
  host.addEventListener('message', e => {
    if (e.data !== 'maximized' && e.data !== 'normal') return;
    maximized = e.data === 'maximized';
    zoomIcon();
  });
  fullscreen = () => host.postMessage('zoom');
  const pondToolbar = toolbar;
  toolbar = () => { pondToolbar(); zoomIcon(); };

  let revealing = false;
  nav.addEventListener('pointerdown', e => {
    cancelGesture();
    revealing = document.body.classList.contains('idle');
    if (e.target !== nav || !e.isPrimary || e.button !== 0) return;
    e.preventDefault();
    if (!revealing) host.postMessage('drag');
  });
  // Touch can retarget its compatibility click to a button revealed by wake().
  nav.addEventListener('click', e => {
    if (revealing && e.detail > 0) {
      e.preventDefault();
      e.stopImmediatePropagation();
    }
  }, true);
  document.addEventListener('keydown', e => {
    if (e.isComposing || e.altKey || e.metaKey || e.shiftKey) return;
    const escape = !e.ctrlKey && e.key === 'Escape';
    if (!escape && !(e.ctrlKey && e.code === 'KeyK')) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    if (e.repeat) return;
    if (escape && !panel.hidden) {
      menu(false);
      $('prefs').focus();
    } else back();
  }, true);

  // start() loads all images and draws the first frame synchronously in setPanel.
  // A hidden WebView may suspend animation frames until the host receives ready.
  const startPond = start;
  start = async () => {
    try {
      await startPond();
    } catch (error) {
      host.postMessage('failed');
      throw error;
    }
    host.postMessage('ready');
  };
})();
