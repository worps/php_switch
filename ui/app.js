'use strict';
const $ = (s) => document.querySelector(s);
const svg = (name, size = 17) =>
  `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.85" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${icons[name]}</svg>`;
const esc = (s) =>
  String(s ?? '').replace(
    /[&<>"']/g,
    (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c],
  );
const btn = (action, icon, text = '', title = '', value = '', cls = '') =>
  `<button class="${cls} ${!text ? 'icon' : ''}" data-action="${action}" data-value="${esc(value)}" title="${esc(title)}" aria-label="${esc(title || text)}">${icon ? svg(icon) : ''}${esc(text)}</button>`;
const pages = {
  versions: ['layers', '版本管理'],
  download: ['download', '下载 PHP'],
  extensions: ['puzzle', '扩展中心'],
  settings: ['settings', '环境设置'],
};
let page = 'versions',
  state = { items: [], active: '', system: false },
  packages = null,
  historyMode = false,
  filter = '';
let pending = null,
  messageTimer,
  catalogError = '',
  build = '64-ts',
  extensionVersion = '';
const current = () => state.items.find((i) => i.id === state.active);
const ts = (r) => (r.ts ? 'TS' : 'NTS');
const arch = (r) => (r.bits === 64 ? 'x64' : 'x86');
const label = (i) => (i.runtime ? `PHP ${esc(i.runtime.version)}` : esc(i.id));
const tag = (text) => `<span class="tag">${esc(text)}</span>`;

function toast(text, err = false) {
  const el = $('#toast');
  clearTimeout(messageTimer);
  el.className = err ? 'visible error' : 'visible';
  el.innerHTML = svg(err ? 'circle-alert' : 'circle-check') + `<span>${esc(text)}</span>`;
  messageTimer = setTimeout(() => (el.className = ''), err ? 8000 : 2800);
}
function request(action, params = {}) {
  if (pending) return;
  pending = action;
  document.body.classList.add('busy');
  window.ipc.postMessage(JSON.stringify({ action, ...params }));
}
window.progress = (text) => {
  if ($('#progress')) $('#progress').textContent = text;
};
window.receive = (result) => {
  const action = pending;
  pending = null;
  document.body.classList.remove('busy');
  if (result.error) {
    if (action === 'catalog') catalogError = result.error;
    else toast(result.error, result.error !== '已取消下载');
  }
  if (result.items) state = result;
  if (result.packages) {
    packages = result.packages;
    historyMode = result.history;
    catalogError = '';
  }
  if (action === 'install' && result.items) page = 'versions';
  if (result.message) toast(result.message);
  if (!['terminal', 'extension', 'ini', 'folder'].includes(action)) render();
};

function render() {
  $('aside').innerHTML = `<div class="brand"><b>${svg('arrow-right-left', 22)}</b>PHP Switch</div>
    <nav>${Object.entries(pages)
      .map(([key, [icon, title]]) => btn('nav', icon, title, '', key, key === page ? 'selected' : ''))
      .join('')}</nav>
    <div class="bottom">${btn('folder', 'folder-open', 'PHP 目录', '打开 PHP 根目录')}
    <div class="meta"><span>PHP Switch</span><span>v1.0.1</span></div></div>`;
  let actions = btn('refresh', 'refresh-cw', '', '重新检测 PHP 版本和扩展');
  if (page === 'versions') actions += btn('nav', 'plus', '下载 PHP', '', 'download', 'primary');
  if (page === 'download')
    actions =
      btn('extension', 'external-link', 'PHP 官网', '', 'php') +
      btn('reload', 'refresh-cw', '', '刷新下载列表');
  if (page === 'extensions') actions += btn('extension', 'external-link', 'PECL 目录', '', 'pecl');
  $('main').innerHTML = `<header><h1>${pages[page][1]}</h1><div class="actions">${actions}</div></header>
    <div class="body">${{ versions, download, extensions, settings }[page]()}</div>
    <footer><div class="status"><i class="dot ${current()?.runtime ? '' : 'off'}"></i>${current() ? label(current()) : '尚未选择版本'}</div>
    ${btn('nav', 'monitor-cog', state.needsSync ? '系统 PATH 待同步' : state.system === true ? '系统 PATH 已启用' : state.system === null ? 'PATH 状态未知' : '仅专用终端', '查看环境设置', 'settings')}</footer>`;
}

function versions() {
  const item = current(),
    r = item?.runtime;
  if (!state.root)
    return `<div class="empty">${pending ? svg('loader-circle', 24) : svg('circle-alert', 24)}${pending ? '正在检测本地 PHP…' : '检测失败，请刷新重试'}</div>`;
  if (!state.items.length)
    return `<div class="empty">${svg('package', 36)}<h2>还没有安装 PHP</h2>${btn('nav', 'download', '下载 PHP', '', 'download', 'primary')}${btn('folder', 'folder-open', '打开 PHP 目录')}</div>`;
  const summary = r
    ? `<section class="summary"><div class="overview"><div class="caption"><i class="dot"></i>当前版本</div>
    <div class="title"><strong>${label(item)}</strong>${tag(arch(r))}${tag(ts(r))}</div>
    <div class="path" title="${esc(item.path)}">${esc(item.path)}</div></div>
    <div class="actions">${btn('ini', 'file-cog', 'php.ini', '编辑当前 php.ini', item.id)}${btn('terminal', 'square-terminal', '打开终端', '使用选中版本打开命令提示符', '', 'terminal')}</div></section>`
    : '';
  return `${summary}<div class="subhead"><h2>已安装版本 <span>${state.items.length}</span></h2>${btn('folder', 'folder-open', '打开目录', '打开 PHP 根目录', '', 'text')}</div>
    <div class="grid"><div class="row head"><span>PHP 版本</span><span>架构</span><span>线程安全</span><span>Xdebug</span><span>操作</span></div>
    ${state.items
      .map((i) => {
        const r = i.runtime,
          active = i.id === state.active;
        return `<div class="row ${active ? 'active' : ''}"><div class="ver"><b title="${esc(i.path)}">${label(i)}</b>${active ? '<span class="current">当前</span>' : ''}</div>
       ${
         r
           ? `<span>${arch(r)}</span><span title="${r.ts ? '线程安全' : '非线程安全'}">${ts(r)}</span>
       <div class="debug"><button class="toggle ${r.xdebug ? 'on' : ''}" role="switch" aria-checked="${!!r.xdebug}" aria-label="${label(i)} Xdebug" data-action="xdebug" data-value="${esc(i.id)}" title="${r.xdebug ? '关闭 Xdebug ' + esc(r.xdebug) : i.dll ? '开启 Xdebug' : '获取 Xdebug DLL'}"></button><span>${r.xdebug ? esc(r.xdebug) : i.dll ? '关闭' : '未安装'}</span></div>`
           : `<span class="failure" title="${esc(i.error)}">${esc(i.error)}</span>`
       }
       <div class="actions">${btn('folder', 'folder', '', '打开版本目录', i.id)}${btn('ini', 'file-pen-line', '', '编辑 php.ini', i.id)}
       ${active && r ? `<span class="inuse">${svg('check', 15)}使用中</span>` : r ? btn('activate', '', '切换', '切换至 ' + i.id, i.id, 'switch') : btn('error', 'circle-alert', '', '查看错误', i.error)}</div></div>`;
      })
      .join('')}</div>`;
}

function download() {
  const builds = [
    ['64-ts', 'x64 · TS'],
    ['64-nts', 'x64 · NTS'],
    ['32-ts', 'x86 · TS'],
    ['32-nts', 'x86 · NTS'],
  ];
  return `<div class="tabs">${['正式发布', '历史归档'].map((t, i) => btn('catalog', '', t, '', i, historyMode === !!i ? 'chosen' : '')).join('')}</div>
  <div class="filters"><label>${svg('search')}<input placeholder="搜索版本号，如 8.2.29" value="${esc(filter)}" id="filter" aria-label="搜索版本"></label>
  <select id="build" aria-label="架构与线程安全">${builds.map(([id, t]) => `<option value="${id}" ${id === build ? 'selected' : ''}>${t}</option>`).join('')}</select></div>
  <div class="notice">${svg(historyMode ? 'info' : 'shield-check')}${historyMode ? '历史包通过 HTTPS 下载，部分版本已停止维护，未提供 SHA-256。' : '来源：PHP 官方 Windows 发行包 · SHA-256 校验'}</div>
  <div id="results">${results()}</div>`;
}
function results() {
  if (catalogError)
    return `<div class="empty">${esc(catalogError)}${btn('reload', 'refresh-cw', '重试')}</div>`;
  if (!packages)
    return `<div class="empty loading">${svg('loader-circle', 24)}正在读取版本列表…${btn('cancel', 'x', '取消')}</div>`;
  const list = packages.filter(
    (p) => `${p.bits}-${ts(p).toLowerCase()}` === build && p.version.includes(filter.trim()),
  );
  if (!list.length) return '<div class="empty">未找到匹配版本</div>';
  return `<div class="grid">${list
    .map((p) => {
      const installed = state.items.some(
        (i) =>
          i.runtime && i.runtime.version === p.version && i.runtime.ts === p.ts && i.runtime.bits === p.bits,
      );
      return `<div class="package"><b>PHP ${esc(p.version)}</b><span>${arch(p)} · ${ts(p)}</span><span>${esc(p.compiler)}</span><span>${esc(p.size)}</span>
      ${installed ? `<span class="inuse">${svg('check', 15)}已安装</span>` : btn('install', 'download', '安装', p.file, p.file, 'small')}</div>`;
    })
    .join('')}</div>`;
}

function extensions() {
  const item = state.items.find((i) => i.id === extensionVersion) || current(),
    r = item?.runtime;
  const loaded = r?.extensions.map((x) => x.toLowerCase()) || [];
  const packages = ['Xdebug', 'Redis', 'Imagick', 'MongoDB', 'APCu', 'igbinary', 'YAML', 'Memcached', 'SSH2'];
  return `<div class="filters">${
    item
      ? `<select id="runtime" aria-label="PHP 版本">${state.items
          .filter((i) => i.runtime)
          .map(
            (i) =>
              `<option value="${esc(i.id)}" ${i === item ? 'selected' : ''}>${label(i)} · ${arch(i.runtime)} · ${ts(i.runtime)}</option>`,
          )
          .join(
            '',
          )}</select>${btn('folder', 'folder-open', '版本目录', '', item.id)}${btn('ini', 'file-cog', 'php.ini', '', item.id)}`
      : ''
  }</div>
    <div class="subhead"><h2>扩展下载</h2><form id="lookup"><input name="ext" placeholder="其他 PECL 扩展名" required pattern="[a-zA-Z0-9_\\-]{1,60}"><button class="icon" title="打开 Windows 下载目录">${svg('arrow-up-right')}</button></form></div>
    <div class="exts">${packages.map((name) => `<button data-action="extension" data-value="${name.toLowerCase()}" title="打开 ${name} 下载页">${svg('puzzle')}<b>${name}</b>${loaded.includes(name.toLowerCase()) ? '<i class="dot"></i>' : ''}${svg('arrow-up-right', 16)}</button>`).join('')}</div>
    ${r ? `<div class="subhead"><h2>已加载扩展 <span>${loaded.length}</span></h2></div><div class="tags">${r.extensions.slice().sort().map(tag).join('')}</div>` : ''}`;
}

function settings() {
  const title =
    state.system === null
      ? '无法读取系统 PATH'
      : state.needsSync
        ? '系统 PATH 待同步'
        : state.system
          ? '已设为 Windows 默认 PHP'
          : '仅专用终端';
  const paths = state.pathEntries?.map((p) => `<code>${esc(p)}</code>`).join('<br>');
  const canSet = current()?.runtime && state.system !== null && (!state.system || state.needsSync);
  return `<h2>命令行环境</h2><section class="setting"><div><b>${title}</b>
    ${paths ? `<p>系统 PATH 中的本程序目录</p>${paths}` : ''}
    ${!state.system || state.needsSync ? `<p>目标版本目录</p><code>${esc(current()?.path || '未选择版本')}</code>` : ''}</div>
    <div class="actions path-actions">${canSet ? btn('path', 'shield-check', state.needsSync ? '同步 PATH' : '设为系统默认', '', 'enable', 'primary') : ''}
    ${state.system ? btn('path', 'x', '移除 PATH', '', 'disable') : ''}</div></section>
    <section class="setting"><div><b>PHP 版本目录</b><p></p><code>${esc(state.root)}\\php</code></div>${btn('folder', 'folder-open', '打开目录')}</section>
    <section class="setting"><div><b>当前配置文件</b><p></p><code>${current() ? esc(current().path) + '\\php.ini' : '未选择版本'}</code></div>${current() ? btn('ini', 'file-pen-line', '编辑配置', '', current().id) : ''}</section>
    <section class="setting"><div><b>关闭主窗口</b><p>最小化到系统托盘</p></div>${svg('monitor-cog', 21)}</section>`;
}

function confirmAction(title, text, accept, run) {
  const dialog = $('dialog');
  dialog.innerHTML = `<h2>${esc(title)}</h2><p>${esc(text)}</p><div class="actions"><button type="button" id="cancel" autofocus>取消</button><button type="button" id="confirm" class="primary">${esc(accept)}</button></div>`;
  function dismiss(e) {
    e.preventDefault();
    e.stopPropagation();
    dialog.hidden = true;
    dialog.close();
    dialog.replaceChildren();
  }
  dialog.oncancel = dismiss;
  dialog.querySelector('#cancel').onclick = dismiss;
  dialog.querySelector('#confirm').onclick = (e) => {
    dismiss(e);
    run();
  };
  dialog.hidden = false;
  dialog.showModal();
}
function fetchCatalog(history) {
  historyMode = history;
  packages = null;
  catalogError = '';
  render();
  request('catalog', { history });
}
function install(file) {
  $('#results').innerHTML =
    `<div class="empty loading">${svg('loader-circle', 26)}<b id="progress">准备下载…</b>${btn('cancel', 'x', '取消下载')}</div>`;
  request('install', { file });
}
document.addEventListener('click', (e) => {
  const el = e.target.closest('[data-action]');
  if (!el) return;
  if (el.dataset.action === 'cancel') {
    window.ipc.postMessage('cancel');
    el.disabled = true;
    el.textContent = '正在取消…';
    return;
  }
  if (pending) return;
  const { action, value } = el.dataset;
  switch (action) {
    case 'nav':
      page = value;
      extensionVersion = '';
      if (page === 'download' && !packages) fetchCatalog(historyMode);
      else render();
      break;
    case 'ini':
    case 'folder':
    case 'activate':
      request(action, { id: value });
      break;
    case 'xdebug': {
      const i = state.items.find((i) => i.id === value);
      if (!i.dll && !i.runtime.xdebug)
        confirmAction(
          '未找到 Xdebug',
          `需要 ${label(i)} · ${arch(i.runtime)} · ${ts(i.runtime)} 对应的 DLL。将文件放入该版本的 ext 目录，再刷新列表。`,
          '打开下载页',
          () => request('extension', { name: 'xdebug' }),
        );
      else request(action, { id: value, on: !i.runtime.xdebug });
      break;
    }
    case 'extension':
      request(action, { name: value });
      break;
    case 'reload':
      fetchCatalog(historyMode);
      break;
    case 'catalog':
      fetchCatalog(value === '1');
      break;
    case 'install':
      if (historyMode)
        confirmAction(
          '安装历史版本？',
          `${value}\n此归档无官方哈希，安装时将运行下载的 php.exe 进行版本验证。`,
          '继续安装',
          () => install(value),
        );
      else install(value);
      break;
    case 'path': {
      const on = value === 'enable';
      confirmAction(
        on ? (state.needsSync ? '同步系统 PATH？' : '设为系统默认 PHP？') : '移除系统 PATH 入口？',
        on
          ? `将 ${current().path} 放到系统 PATH 首位，替换本程序的旧入口，对所有用户生效。仅限可信安装目录。切换版本时需管理员授权，重新打开终端后生效。`
          : '移除本程序的版本目录和旧版 bin 入口，其他 PATH 条目保持不变。需管理员授权。',
        on ? (state.needsSync ? '确认同步' : '确认启用') : '确认移除',
        () => request(action, { on }),
      );
      break;
    }
    case 'error':
      toast(value, true);
      break;
    default:
      request(action);
  }
});
document.addEventListener('input', (e) => {
  if (e.target.id === 'filter') {
    filter = e.target.value;
    $('#results').innerHTML = results();
  }
});
document.addEventListener('change', (e) => {
  if (e.target.id === 'build') {
    build = e.target.value;
    $('#results').innerHTML = results();
  }
  if (e.target.id === 'runtime') {
    extensionVersion = e.target.value;
    render();
  }
});
document.addEventListener('submit', (e) => {
  e.preventDefault();
  request('extension', { name: e.target.elements.ext.value.trim().toLowerCase() });
});
request('refresh');
render();
