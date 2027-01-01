(() => {
  const desktop = document.querySelector('#desktop');
  if (!desktop) return;
  const toolbar = document.querySelector('.preview-toolbar');
  const button = (label, action, className = 'demo-button') => {
    const element = document.createElement('button');
    element.type = 'button';
    element.className = className;
    element.textContent = label;
    element.addEventListener('click', action);
    return element;
  };
  const defaults = () => ({ x: 0, y: 0, size: 'M', visible: true, locked: false, opacity: 85, blur: 14, shade: 25, tone: 'normal' });
  const widgets = [
    ['clock', '時鐘與台灣月曆', '.clock-island'], ['weather', '天氣', '.weather-island'],
    ['system', 'CPU／RAM', '.capsule:not(.network)'], ['network', '網路', '.network'],
    ['music', '音樂', '.music-island'], ['air', '台灣空品', '.air-island'],
    ['muse', 'Muse', '.av-wrap:nth-child(1)'], ['dot', 'Dot', '.av-wrap:nth-child(2)']
  ].map(([id, name, selector]) => ({ id, name, node: desktop.querySelector(selector), state: defaults() }));
  const find = id => widgets.find(widget => widget.id === id);
  const calendarData = JSON.parse(document.getElementById('desktop-calendar-data')?.textContent || '{}');
  const dateKey = (year, month, day) => String(year) + String(month).padStart(2, '0') + String(day).padStart(2, '0');
  let activePanel = '';
  let managerChoice = 'clock';
  let focusReturn = null;
  const position = widget => {
    const { node, state } = widget;
    node.style.setProperty('--x', state.x + 'px');
    node.style.setProperty('--y', state.y + 'px');
  };
  function apply(widget) {
    const { node, state, grip } = widget;
    node.hidden = !state.visible;
    node.style.setProperty('--size', { S: .86, M: 1, L: 1.12 }[state.size]);
    node.style.setProperty('--opacity', state.opacity + '%');
    node.style.setProperty('--blur', state.blur + 'px');
    node.style.setProperty('--shade', state.shade / 100);
    node.dataset.tone = state.tone;
    grip.setAttribute('aria-disabled', String(state.locked));
    position(widget);
  }
  function move(widget, dx, dy) {
    const { node, state } = widget;
    const rect = node.getBoundingClientRect();
    const bounds = desktop.getBoundingClientRect();
    const clamp = (value, low, high) => Math.min(high, Math.max(low, value));
    state.x += clamp(dx, bounds.left + 5 - rect.left, Math.max(0, bounds.right - 5 - rect.right));
    state.y += clamp(dy, bounds.top + 5 - rect.top, Math.max(0, bounds.bottom - 5 - rect.bottom));
    position(widget);
  }
  for (const widget of widgets) {
    const { node, state } = widget;
    node.classList.add('demo-widget');
    const grip = button('⠿', () => {}, 'widget-grip');
    grip.setAttribute('aria-label', '移動' + widget.name + '，也可用方向鍵');
    grip.title = '拖曳移動';
    widget.grip = grip;
    node.prepend(grip);
    grip.addEventListener('keydown', event => {
      const direction = { ArrowLeft: [-8, 0], ArrowRight: [8, 0], ArrowUp: [0, -8], ArrowDown: [0, 8] }[event.key];
      if (!direction || state.locked) return;
      event.preventDefault();
      move(widget, ...direction);
    });
    grip.addEventListener('pointerdown', event => {
      if (state.locked || event.button !== 0) return;
      grip.setPointerCapture(event.pointerId);
      node.classList.add('is-dragging');
      let x = event.clientX, y = event.clientY;
      const drag = next => {
        move(widget, next.clientX - x, next.clientY - y);
        x = next.clientX;
        y = next.clientY;
      };
      const stop = () => {
        node.classList.remove('is-dragging');
        grip.removeEventListener('pointermove', drag);
        move(widget, Math.round(state.x / 8) * 8 - state.x, Math.round(state.y / 8) * 8 - state.y);
      };
      grip.addEventListener('pointermove', drag);
      grip.addEventListener('lostpointercapture', stop, { once: true });
    });
    node.addEventListener('contextmenu', event => {
      event.preventDefault();
      managerChoice = widget.id;
      showPanel('manager');
    });
    apply(widget);
  }
  const panel = document.createElement('section');
  panel.className = 'demo-overlay';
  panel.id = 'desktop-demo-panel';
  panel.hidden = true;
  panel.tabIndex = -1;
  panel.setAttribute('aria-labelledby', 'desktop-demo-title');
  desktop.append(panel);
  const controls = document.createElement('div');
  controls.className = 'demo-actions';
  const manager = button('掛件管理', () => showPanel('manager', manager));
  manager.setAttribute('aria-controls', panel.id);
  manager.setAttribute('aria-expanded', 'false');
  const reset = button('重置桌面', () => {
    for (const widget of widgets) {
      Object.assign(widget.state, defaults());
      apply(widget);
    }
    if (activePanel === 'manager') renderPanel();
  });
  controls.append(manager, reset);
  toolbar.append(controls);
  function closePanel() {
    panel.hidden = true;
    activePanel = '';
    manager.setAttribute('aria-expanded', 'false');
    if (focusReturn?.isConnected) focusReturn.focus();
  }
  function showPanel(id, trigger = document.activeElement) {
    if (activePanel === id) { closePanel(); return; }
    focusReturn = trigger;
    activePanel = id;
    panel.hidden = false;
    manager.setAttribute('aria-expanded', String(id === 'manager'));
    renderPanel();
    panel.focus();
  }
  desktop.parentElement.addEventListener('keydown', event => {
    if (event.key === 'Escape' && !panel.hidden) closePanel();
  });
  const heading = title => {
    const header = document.createElement('header');
    const h = document.createElement('h3');
    h.id = 'desktop-demo-title';
    h.textContent = title;
    const close = button('✕', closePanel);
    close.setAttribute('aria-label', '關閉面板');
    header.append(h, close);
    panel.replaceChildren(header);
  };
  function labeled(parent, text, control, className = '') {
    const label = document.createElement('label');
    label.className = className;
    const caption = document.createElement('span');
    caption.textContent = text;
    label.append(caption, control);
    parent.append(label);
    return label;
  }
  function checkbox(parent, label, value, action) {
    const input = document.createElement('input');
    input.type = 'checkbox';
    input.checked = value;
    input.onchange = () => action(input.checked);
    labeled(parent, label, input, 'toggle-row');
  }
  function select(parent, text, options, value, action) {
    const control = document.createElement('select');
    for (const [key, name] of options) control.add(new Option(name, key));
    control.value = value;
    control.onchange = () => action(control.value);
    labeled(parent, text, control);
  }
  function renderManager() {
    heading('掛件管理中心');
    select(panel, '調整掛件', widgets.map(w => [w.id, w.name]), managerChoice, id => {
      managerChoice = id;
      renderManager();
      panel.querySelector('select').focus();
    });
    const widget = find(managerChoice);
    const row = document.createElement('div');
    row.className = 'settings-row';
    panel.append(row);
    checkbox(row, '顯示', widget.state.visible, value => { widget.state.visible = value; apply(widget); });
    checkbox(row, '鎖定位置', widget.state.locked, value => { widget.state.locked = value; apply(widget); });
    select(row, '尺寸', ['S', 'M', 'L'].map(size => [size, size]), widget.state.size, value => {
      widget.state.size = value;
      apply(widget);
    });
    let all = false;
    checkbox(panel, '這次外觀調整套用至全部掛件', all, value => { all = value; });
    function update(key, value) {
      for (const target of all ? widgets : [widget]) {
        target.state[key] = value;
        apply(target);
      }
    }
    for (const [key, label, min, max] of [
      ['opacity', '玻璃底色濃度', 15, 100], ['blur', '背景模糊', 0, 30], ['shade', '陰影', 0, 60]
    ]) {
      const input = document.createElement('input');
      input.type = 'range';
      input.min = min;
      input.max = max;
      input.value = widget.state[key];
      const caption = labeled(panel, label + ' ' + input.value, input).firstElementChild;
      input.oninput = () => { caption.textContent = label + ' ' + input.value; update(key, Number(input.value)); };
    }
    select(panel, '底色', [['normal', '標準'], ['deep', '深色']], widget.state.tone, value => update('tone', value));
  }
  const dateParts = () => Object.fromEntries(new Intl.DateTimeFormat('zh-TW', {
    timeZone: 'Asia/Taipei', year: 'numeric', month: 'numeric', day: 'numeric',
    hour: '2-digit', minute: '2-digit', second: '2-digit', weekday: 'long', hourCycle: 'h23'
  }).formatToParts().map(part => [part.type, part.value]));
  const clock = find('clock').node;
  function tick() {
    const date = dateParts();
    clock.querySelector('.meta').textContent = date.month + ' 月 ' + date.day + ' 日　' + date.weekday;
    clock.querySelector('strong').textContent = date.hour + ':' + date.minute;
    clock.querySelector('.clockline span').textContent = date.second;
    const data = calendarData[dateKey(date.year, date.month, date.day)];
    clock.querySelector('.clockfoot span').textContent = data ? '農曆' + data[0] : '台灣時間';
  }
  tick();
  setInterval(tick, 1000);
  let monthOffset = 0;
  function renderCalendar() {
    heading('台灣月曆');
    const today = dateParts();
    const start = new Date(Date.UTC(+today.year, +today.month - 1 + monthOffset, 1));
    const year = start.getUTCFullYear(), month = start.getUTCMonth();
    const head = document.createElement('div');
    head.className = 'calendar-head';
    const title = document.createElement('strong');
    title.textContent = year + ' 年 ' + (month + 1) + ' 月';
    head.append(button('上個月', () => { monthOffset--; renderCalendar(); }), title,
      button('下個月', () => { monthOffset++; renderCalendar(); }));
    const grid = document.createElement('div');
    grid.className = 'calendar-grid';
    const dates = ['日', '一', '二', '三', '四', '五', '六'];
    dates.push(...Array(start.getUTCDay()).fill(''));
    const count = new Date(Date.UTC(year, month + 1, 0)).getUTCDate();
    for (let day = 1; day <= count; day++) dates.push(day);
    for (const [index, day] of dates.entries()) {
      const cell = document.createElement('span');
      cell.textContent = day;
      if (index >= 7 && day) {
        const info = calendarData[dateKey(year, month + 1, day)];
        if (info?.[2]) cell.classList.add('calendar-holiday');
        if (info) cell.title = '農曆' + info[0] + (info[1] ? ' · ' + info[1] : '');
        if (info?.[1]) {
          const holiday = document.createElement('small');
          holiday.textContent = info[1];
          cell.append(holiday);
        }
      }
      if (!monthOffset && day === +today.day) { cell.classList.add('today'); cell.setAttribute('aria-current', 'date'); }
      grid.append(cell);
    }
    panel.append(head, grid);
    if (year === 2026 || year === 2027) {
      const source = document.createElement('p');
      source.textContent = '假日依台灣政府行政機關辦公日曆表。';
      panel.append(source);
    }
  }
  clock.querySelector('.clockfoot span:last-child').replaceWith(button('月曆', event => {
    monthOffset = 0;
    showPanel('clock', event.currentTarget);
  }));
  const weather = find('weather').node;
  const places = { 臺北市: [18, '多雲', 21, 15], 臺中市: [22, '晴時多雲', 25, 17], 高雄市: [24, '晴', 27, 19], 宜蘭縣: [17, '陰有雨', 19, 14] };
  let place = '臺北市';
  weather.querySelector('.weatherfoot span:last-child').replaceWith(button('預報', event => showPanel('weather', event.currentTarget)));
  function renderForecast() {
    heading('天氣預報 · 示意');
    select(panel, '縣市', Object.keys(places).map(name => [name, name]), place, value => {
      place = value;
      const [temperature, summary, high, low] = places[place];
      weather.querySelector('.meta').textContent = place + ' · 天氣';
      weather.querySelector('.temperature').textContent = temperature + '°';
      weather.querySelector('.weatherline .sub').textContent = summary;
      weather.querySelector('.weatherfoot span').textContent = '↑ ' + high + '°　↓ ' + low + '°';
      renderForecast();
      panel.querySelector('select').focus();
    });
    const grid = document.createElement('div');
    grid.className = 'forecast-grid';
    const [, summary, high, low] = places[place];
    for (const [i, label] of ['今天', '明天', '後天', '第 4 天'].entries()) {
      const cell = document.createElement('div');
      for (const text of [label, summary, (low + i % 2) + '–' + (high + i % 3) + '°']) {
        const line = document.createElement('span');
        line.textContent = text;
        cell.append(line);
      }
      grid.append(cell);
    }
    panel.append(grid);
  }
  const air = find('air').node;
  const regions = [];
  const mapPaths = Array.from(air.querySelectorAll('.map-svg path'));
  for (const row of air.querySelectorAll('.regions > div')) {
    const regionIndex = regions.length;
    const name = row.querySelector('span').textContent.trim();
    const value = Number(row.querySelector('strong').textContent);
    const selectRegion = button('', () => {
      for (const region of regions) region.setAttribute('aria-pressed', String(region === selectRegion));
      for (const [index, path] of mapPaths.entries()) path.dataset.selected = String(index === regionIndex);
      const grade = value <= 50 ? '良好' : value <= 100 ? '普通' : '敏感族群不健康';
      air.querySelector('.air-stamp b').textContent = name + ' · ' + grade;
    }, '');
    selectRegion.append(...row.childNodes);
    selectRegion.setAttribute('aria-pressed', String(!regions.length));
    row.replaceChildren(selectRegion);
    regions.push(selectRegion);
    mapPaths[regionIndex]?.addEventListener('click', () => selectRegion.click());
  }
  mapPaths[0].dataset.selected = 'true';
  const music = find('music').node;
  const audio = new Audio();
  let tracks = [], trackIndex = 0;
  const playback = music.querySelector('.controls-icons');
  playback.removeAttribute('aria-hidden');
  const playlist = button('選音檔', event => showPanel('music', event.currentTarget), 'music-control');
  const play = button('播放', () => {
    if (!tracks.length) { showPanel('music', play); return; }
    if (audio.paused) startAudio();
    else audio.pause();
  }, 'music-control');
  const previous = button('⏮', () => changeTrack(-1), 'music-control');
  previous.setAttribute('aria-label', '上一首');
  const next = button('⏭', () => changeTrack(1), 'music-control');
  next.setAttribute('aria-label', '下一首');
  playback.replaceChildren(previous, play, next, playlist);
  music.querySelector('.music-copy strong').textContent = '音樂播放器';
  const trackName = music.querySelector('.music-copy small');
  trackName.textContent = '選擇本機音檔';
  const time = document.createElement('span');
  time.className = 'music-time';
  playback.after(time);
  const timeText = seconds => Math.floor(seconds / 60) + ':' + String(Math.floor(seconds % 60)).padStart(2, '0');
  const updatePlayback = () => {
    play.textContent = audio.paused ? '播放' : '暫停';
    music.dataset.playing = String(!audio.paused);
    time.textContent = Number.isFinite(audio.duration) ? timeText(audio.currentTime) + ' / ' + timeText(audio.duration) : '';
  };
  audio.addEventListener('play', updatePlayback);
  audio.addEventListener('pause', updatePlayback);
  audio.addEventListener('timeupdate', updatePlayback);
  audio.addEventListener('loadedmetadata', updatePlayback);
  audio.addEventListener('ended', () => changeTrack(1));
  function startAudio() {
    audio.play().catch(() => { trackName.textContent = '無法播放這個音檔'; });
  }
  function changeTrack(step, autoplay = true) {
    if (!tracks.length) return;
    trackIndex = (trackIndex + step + tracks.length) % tracks.length;
    audio.src = tracks[trackIndex].url;
    trackName.textContent = tracks[trackIndex].name;
    if (autoplay) startAudio();
  }
  function renderMusic() {
    heading('本機音樂');
    const file = document.createElement('input');
    file.type = 'file';
    file.multiple = true;
    file.accept = 'audio/*';
    file.onchange = () => {
      const selected = Array.from(file.files);
      if (!selected.length) return;
      audio.pause();
      for (const track of tracks) URL.revokeObjectURL(track.url);
      tracks = selected.map(item => ({ name: item.name, url: URL.createObjectURL(item) }));
      trackIndex = 0;
      changeTrack(0, false);
      closePanel();
    };
    labeled(panel, '音檔只在這個瀏覽器頁面播放', file);
  }
  const profiles = {};
  for (const id of ['muse', 'dot']) {
    const widget = find(id);
    const avatar = widget.node.querySelector('.avatar');
    const trigger = button('', event => showPanel(id, event.currentTarget), 'avatar-trigger');
    trigger.setAttribute('aria-label', '設定 ' + widget.name + ' 形象');
    widget.node.insertBefore(trigger, avatar);
    trigger.append(avatar);
    profiles[id] = { avatar, original: avatar.firstElementChild, url: '' };
  }
  function renderAvatar(id) {
    const profile = profiles[id];
    const name = find(id).name;
    heading(name + ' 形象');
    const file = document.createElement('input');
    file.type = 'file';
    file.accept = 'image/png,image/jpeg,image/webp';
    const status = document.createElement('p');
    status.setAttribute('role', 'status');
    file.onchange = () => {
      const image = file.files[0];
      if (!image) return;
      if (!['image/png', 'image/jpeg', 'image/webp'].includes(image.type) || image.size > 12 * 1024 * 1024) {
        status.textContent = '請選擇 12 MB 以下的 PNG、JPG 或 WebP。';
        return;
      }
      const preview = new Image();
      const url = URL.createObjectURL(image);
      preview.alt = name + ' 的自訂形象';
      preview.onload = () => {
        if (profile.url) URL.revokeObjectURL(profile.url);
        profile.url = url;
        profile.avatar.replaceChildren(preview);
        status.textContent = '已更新桌面形象。';
      };
      preview.onerror = () => { URL.revokeObjectURL(url); status.textContent = '無法開啟這張圖片。'; };
      preview.src = url;
    };
    labeled(panel, '匯入自己的形象，圖片只留在這個頁面', file);
    panel.append(button('還原預設形象', () => {
      if (profile.url) URL.revokeObjectURL(profile.url);
      profile.url = '';
      profile.avatar.replaceChildren(profile.original);
      status.textContent = '已還原預設形象。';
    }), status);
  }
  const samples = {
    system: [19, 23, 18, 30, 42, 33, 27, 22, 38, 29, 21, 30, 16, 20],
    network: [12, 16, 38, 22, 50, 72, 44, 58, 24, 21, 40, 35, 18, 26]
  };
  for (const id of Object.keys(samples)) {
    const widget = find(id);
    const details = button('趨勢', event => showPanel(id, event.currentTarget));
    details.style.cssText = 'font-size:10px;margin-top:5px;padding:2px 6px';
    widget.node.append(details);
  }
  function renderSamples(id) {
    heading(find(id).name + ' · 示意趨勢');
    const bars = document.createElement('div');
    bars.className = 'sparkline';
    bars.setAttribute('aria-hidden', 'true');
    for (const value of samples[id]) {
      const bar = document.createElement('i');
      bar.style.setProperty('--v', value + '%');
      bars.append(bar);
    }
    const note = document.createElement('p');
    note.textContent = '掛件以範例資料展示近期變化。';
    panel.append(bars, note);
  }
  function renderPanel() {
    const renderers = { manager: renderManager, clock: renderCalendar, weather: renderForecast, music: renderMusic };
    if (renderers[activePanel]) renderers[activePanel]();
    else if (activePanel in profiles) renderAvatar(activePanel);
    else renderSamples(activePanel);
  }
  desktop.classList.add('demo-ready');
  const copyPrompt = document.querySelector('#copy-muse-prompt');
  if (copyPrompt && navigator.clipboard) {
    const prompt = document.querySelector('#muse-export-prompt');
    const status = document.querySelector('#copy-muse-status');
    copyPrompt.hidden = false;
    copyPrompt.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(prompt.textContent.trim());
        status.textContent = '已複製。';
      } catch {
        status.textContent = '請選取上方文字並手動複製。';
      }
    });
  }
})();
