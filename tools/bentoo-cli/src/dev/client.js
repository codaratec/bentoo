// Development-only. This external script and every created node are transient.
// Never read, clone, persist or send the open document, including encrypted data.
(() => {
  'use strict';
  const script = document.currentScript;
  const loaded = Number(script?.getAttribute('data-bentoo-dev-generation') || '0');
  const mount = () => {
    const panel = document.createElement('div');
    panel.id = '__bentoo_dev_status';
    panel.setAttribute('data-bento-transient', 'native-dev');
    const label = document.createElement('span');
    const refresh = document.createElement('button');
    refresh.type = 'button';
    refresh.textContent = 'Save your document, then refresh this page';
    refresh.hidden = true;
    // Refresh is exclusively a user action. Never infer editor dirty state.
    refresh.addEventListener('click', () => location.reload());
    panel.append(label, refresh);
    const style = document.createElement('style');
    style.setAttribute('data-bento-transient', 'native-dev');
    style.textContent = '#__bentoo_dev_status{position:fixed;z-index:2147483647;right:12px;bottom:12px;max-width:min(680px,90vw);max-height:35vh;overflow:auto;padding:9px 12px;border:1px solid #888;border-radius:8px;background:#171b21;color:#fff;font:12px/1.4 system-ui;white-space:pre-wrap;box-shadow:0 2px 12px #0005}#__bentoo_dev_status button{margin-left:10px;padding:4px 8px;cursor:pointer}';
    document.head.append(style);
    document.body.append(panel);
    let stopped = false;
    addEventListener('pagehide', () => { stopped = true; }, { once: true });
    const poll = async () => {
      if (stopped) return;
      try {
        const response = await fetch('/__bentoo_dev/status', { cache: 'no-store', credentials: 'omit' });
        if (!response.ok) throw Error('status request failed');
        const status = await response.json();
        if (!status || typeof status.generation !== 'number' || typeof status.ready !== 'boolean') throw Error('invalid status');
        label.textContent = status.error
          ? `Native build failed. The loaded document is unchanged.\n${status.error}`
          : status.building ? 'Native build in progress. The loaded document is unchanged.'
          : status.ready && status.generation !== loaded ? `bentoo/${status.app}: a new build is ready. Save your document before a full refresh.`
          : `bentoo/${status.app}: native development · explicit full refresh`;
        refresh.hidden = !status.ready || status.generation === loaded;
      } catch (error) {
        label.textContent = `Native development status unavailable. The loaded document is unchanged.\n${String(error)}`;
      }
      if (!stopped) setTimeout(poll, 500);
    };
    void poll();
  };
  if (document.readyState === 'loading') addEventListener('DOMContentLoaded', mount, { once: true });
  else mount();
})();
