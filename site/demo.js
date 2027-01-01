(() => {
  'use strict';

  /* =====================================================================
   *  Dimensions & Constants (aligned with src/anim.rs & src/drag.rs)
   * ===================================================================== */
  const DIMS = {
    right:  { silent: { w: 8,  h: 72 }, standby: { w: 32,  h: 122 }, peekW: 276, expanded: { w: 288, h: 372 } },
    left:   { silent: { w: 8,  h: 72 }, standby: { w: 32,  h: 122 }, peekW: 276, expanded: { w: 288, h: 372 } },
    top:    { silent: { w: 78, h: 10 }, standby: { w: 188, h: 28  }, peekW: 294, expanded: { w: 300, h: 364 } },
    bottom: { silent: { w: 78, h: 10 }, standby: { w: 188, h: 28  }, peekW: 294, expanded: { w: 300, h: 364 } },
  };

  const DOCK_CODE = { right: 'R', left: 'L', top: 'T', bottom: 'B' };
  const DOCK_ARROW = { right: '▸', left: '◂', top: '▴', bottom: '▾' };
  const CHEV_OPEN = { right: '‹', left: '›', top: '▾', bottom: '▴' };
  const CHEV_CLOSE = { right: '›', left: '‹', top: '▴', bottom: '▾' };
  const PLATEN_DEG = { right: 0, bottom: 90, left: 180, top: -90 };

  const STYLE_META = {
    morph:  { label: 'A · MORPH',  ewV: 56, ehV: 156, ewH: 220, ehH: 56 },
    platen: { label: 'B · PLATEN', ewV: 56, ehV: 156, ewH: 220, ehH: 56 },
    beacon: { label: 'C · BEACON', ewV: 58, ehV: 220, ewH: 276, ehH: 58 },
  };

  const DRAG_THRESHOLD_PX = 6;
  const DETACH_PX = 56;
  const REATTACH_PX = 38;
  const EDGE_HYST_PX = 10;
  const MAGNET_PX = 6;
  const PEEK_DURATION_MS = 6000;
  const SILENT_RETURN_GRACE_MS = 800;
  const TOP_DWELL_MS = 320;

  /* =====================================================================
   *  Seed Data
   * ===================================================================== */
  function createInitialItems() {
    return [
      {
        id: 'n-1',
        convId: '8f3a1c2e',
        kind: 'approval',
        title: '请求授权 · 校验 Release 构建与测试',
        body: 'cargo test --quiet; cargo build --release',
        isCmd: true,
        time: '刚刚',
        read: false,
      },
      {
        id: 'n-2',
        convId: '4b9d72a1',
        kind: 'question',
        title: '待回答 · 通知栏交互与提交确认',
        body: '工作区除本次改动外还有文档更新未提交，希望合并提交还是拆分为独立提交？',
        isCmd: false,
        time: '2分钟前',
        read: false,
      },
      {
        id: 'n-3',
        convId: 'c1e50a44',
        kind: 'finished',
        title: 'DPI Scaling & Dock Calibration',
        body: '会话已完成，点击直达对应对话',
        isCmd: false,
        time: '12分钟前',
        read: true,
      },
      {
        id: 'n-4',
        convId: '7d22f908',
        kind: 'approval',
        title: '请求授权 · WPN Snapshot Read-Only Probe',
        body: 'agy-notif-bar.exe --check',
        isCmd: true,
        time: '28分钟前',
        read: true,
      },
    ];
  }

  const SIM_POOL = {
    approval: [
      {
        convId: 'a71c9e02',
        title: '请求授权 · 四向贴边热插拔回归测试',
        body: 'cargo test --quiet win_util::tests',
        isCmd: true,
      },
      {
        convId: 'b38d14f6',
        title: '请求授权 · UIA 冷启动延迟探测',
        body: '.\\target\\release\\agy-notif-bar.exe --jump-test',
        isCmd: true,
      },
      {
        convId: 'e54f21c8',
        title: '请求授权 · GitHub Pages 静态资源校验',
        body: 'node --check site/demo.js',
        isCmd: true,
      },
    ],
    question: [
      {
        convId: 'c90f1504',
        title: '待回答 · 通知栏交互与提交确认',
        body: '工作区除本次改动外还有文档更新未提交，希望合并提交还是拆分为独立提交？',
        isCmd: false,
      },
      {
        convId: '4e18b27a',
        title: '待回答 · 拖曳吸附样式偏好',
        body: '是否保留默认的真态换向舱，并同步更新在线交互演示？',
        isCmd: false,
      },
    ],
    finished: [
      {
        convId: '9c04e31b',
        title: 'Zero-Keyboard UIAutomation Jump',
        body: '会话已完成，点击直达对应对话',
        isCmd: false,
      },
      {
        convId: 'd62a8810',
        title: 'Drag-to-Redock 3 Styles Port',
        body: '会话已完成，点击直达对应对话',
        isCmd: false,
      },
      {
        convId: '2f19b65c',
        title: 'AK/UI Light-Paper Theme Spec',
        body: '会话已完成，点击直达对应对话',
        isCmd: false,
      },
    ],
  };

  /* =====================================================================
   *  DOM References
   * ===================================================================== */
  const el = {
    root: document.documentElement,
    stageViewport: document.getElementById('stage-viewport'),
    stageScaler: document.getElementById('stage-scaler'),
    workSingle: document.getElementById('work-single'),
    jumpBanner: document.getElementById('jump-banner'),
    jumpBannerTag: document.getElementById('jump-banner-tag'),
    jumpBannerText: document.getElementById('jump-banner-text'),

    shell: document.getElementById('ak-shell'),
    shutterStage: document.getElementById('ak-shutter-stage'),
    shutter: document.getElementById('ak-shutter'),
    signalWipe: document.getElementById('ak-signal-wipe'),
    calibReticles: document.getElementById('ak-calib-reticles'),
    expAnchorTick: document.getElementById('exp-anchor-tick'),

    silentView: document.getElementById('view-silent'),
    silentDwellBar: document.getElementById('silent-dwell-bar'),
    standbyView: document.getElementById('view-standby'),
    standbyV: document.getElementById('standby-v'),
    standbyH: document.getElementById('standby-h'),
    sbVHz: document.getElementById('sb-v-hz'),
    sbHHz: document.getElementById('sb-h-hz'),
    sbVCount: document.getElementById('sb-v-count'),
    sbHCount: document.getElementById('sb-h-count'),
    sbVCode: document.getElementById('sb-v-code'),
    sbHLabel: document.getElementById('sb-h-label'),
    sbVChev: document.getElementById('sb-v-chev'),
    sbHChev: document.getElementById('sb-h-chev'),

    peekCode: document.getElementById('peek-code'),
    peekTime: document.getElementById('peek-time'),
    peekTimerPill: document.getElementById('peek-timer-pill'),
    peekHazard: document.getElementById('peek-hazard'),
    peekCloseBtn: document.getElementById('peek-close-btn'),
    peekBody: document.getElementById('peek-body'),
    peekTitle: document.getElementById('peek-title'),
    peekText: document.getElementById('peek-text'),
    peekRibbon: document.getElementById('peek-ribbon'),
    peekReadBtn: document.getElementById('peek-read-btn'),
    peekExpandBtn: document.getElementById('peek-expand-btn'),
    peekProgressFill: document.getElementById('peek-progress-fill'),

    expHeader: document.getElementById('exp-header'),
    expCollapseArrow: document.getElementById('exp-collapse-arrow'),
    expBayNum: document.getElementById('exp-bay-num'),
    expBayLabel: document.getElementById('exp-bay-label'),
    expBayHazard: document.getElementById('exp-bay-hazard'),
    expList: document.getElementById('exp-list'),
    expFooterMeta: document.getElementById('exp-footer-meta'),
    btnAutoJump: document.getElementById('btn-auto-jump'),
    btnPeekAutoHide: document.getElementById('btn-peek-autohide'),
    btnMarkAllRead: document.getElementById('btn-mark-all-read'),
    btnClearAll: document.getElementById('btn-clear-all'),

    dragRail: document.getElementById('drag-rail'),
    dragRailActive: document.getElementById('drag-rail-active'),
    n25: document.getElementById('notch-25'),
    n50: document.getElementById('notch-50'),
    n75: document.getElementById('notch-75'),
    tensionBridge: document.getElementById('tension-bridge'),
    clampStop: document.getElementById('clamp-stop'),
    clampStopBar: document.getElementById('clamp-stop-bar'),
    coordTag: document.getElementById('coord-tag'),
    coordText: document.getElementById('coord-tag-text'),
    coordSnap: document.getElementById('coord-snap-badge'),

    edgePreview: document.getElementById('edge-preview'),
    epSocketTxt: document.getElementById('ep-socket-txt'),
    epCaliperTxt: document.getElementById('ep-caliper-txt'),
    edgeLiveSlider: document.getElementById('edge-live-slider'),
    epLiveTab: document.getElementById('ep-live-tab'),
    epSbVHz: document.getElementById('ep-sb-v-hz'),
    epSbHHz: document.getElementById('ep-sb-h-hz'),
    epSbVCount: document.getElementById('ep-sb-v-count'),
    epSbHCount: document.getElementById('ep-sb-h-count'),
    epSbVCode: document.getElementById('ep-sb-v-code'),
    epSbHLabel: document.getElementById('ep-sb-h-label'),
    epSbVChev: document.getElementById('ep-sb-v-chev'),
    epSbHChev: document.getElementById('ep-sb-h-chev'),

    carrierHwnd: document.getElementById('carrier-hwnd'),
    carSpeedlines: document.getElementById('carrier-speedlines'),
    carSl1: document.querySelector('#carrier-speedlines .sl-1'),
    carSl2: document.querySelector('#carrier-speedlines .sl-2'),
    carSl3: document.querySelector('#carrier-speedlines .sl-3'),

    morphG1: document.getElementById('morph-g1'),
    morphG2: document.getElementById('morph-g2'),
    morphHull: document.getElementById('morph-hull'),
    morphHz: document.getElementById('morph-hz'),
    morphCount: document.getElementById('morph-count'),
    morphCode: document.getElementById('morph-code'),
    morphChev: document.getElementById('morph-chev'),
    morphPod: document.getElementById('morph-pod'),
    morphPodTop: document.getElementById('morph-pod-top'),
    morphPodDir: document.getElementById('morph-pod-dir'),
    morphPodPos: document.getElementById('morph-pod-pos'),
    morphStrutLine: document.getElementById('morph-strut-line'),
    morphJointHull: document.getElementById('morph-joint-hull'),
    morphJointPod: document.getElementById('morph-joint-pod'),
    miniMorph: document.getElementById('mini-morph'),

    octG1: document.getElementById('oct-g1'),
    octG2: document.getElementById('oct-g2'),
    octCore: document.getElementById('oct-core'),
    octTopTxt: document.getElementById('oct-top-txt'),
    octBotTxt: document.getElementById('oct-bot-txt'),
    platenOrbit: document.getElementById('platen-orbit'),
    platenS1: document.getElementById('platen-s1'),
    platenS2: document.getElementById('platen-s2'),
    platenShoe: document.getElementById('platen-shoe'),
    platenHzTop: document.getElementById('platen-hz-top'),
    platenHzBot: document.getElementById('platen-hz-bot'),
    miniPlaten: document.getElementById('mini-platen'),

    beaconConsole: document.getElementById('beacon-console'),
    beaconTopTxt: document.getElementById('beacon-top-txt'),
    beaconDirChip: document.getElementById('beacon-dir-chip'),
    beaconPosTxt: document.getElementById('beacon-pos-txt'),
    beaconHz: document.getElementById('beacon-hz'),
    beaconFlightGroup: document.getElementById('beacon-flight-group'),
    beaconGhost1: document.getElementById('beacon-ghost-1'),
    beaconGhost2: document.getElementById('beacon-ghost-2'),
    beaconHomingGroup: document.getElementById('beacon-homing-group'),
    miniBeacon: document.getElementById('mini-beacon'),

    btnSimApproval: document.getElementById('btn-sim-approval'),
    btnSimQuestion: document.getElementById('btn-sim-question'),
    btnSimFinished: document.getElementById('btn-sim-finished'),
    btnAutoDemo: document.getElementById('btn-auto-demo'),
    btnBgToggle: document.getElementById('btn-bg-toggle'),
    btnReducedMotion: document.getElementById('btn-reduced-motion'),
    btnCopyCmds: document.getElementById('btn-copy-cmds'),
    buildCmds: document.getElementById('build-cmds'),

    telePhasePill: document.getElementById('tele-phase-pill'),
    telePhase: document.getElementById('tele-phase'),
    teleView: document.getElementById('tele-view'),
    teleDock: document.getElementById('tele-dock'),
    teleStyle: document.getElementById('tele-style'),
    teleHint: document.getElementById('tele-hint'),
  };

  /* =====================================================================
   *  Application State
   * ===================================================================== */
  const WORK = { workEl: el.workSingle, workW: 1060, workH: 620 };

  const state = {
    concept: 'morph',
    bgMode: 'light',
    reducedMotion: Boolean(window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)').matches),
    stageScale: 1,

    dock: 'right',
    offset: 124,
    view: 'expanded',

    items: createInitialItems(),
    peekItemId: 'n-1',
    peekTempOffset: null,
    peekDblClickGuard: null,
    autoJump: true,
    peekAutoHide: true,
    peekHoverHold: false,
    peekRemainingMs: PEEK_DURATION_MS,
    peekLastTs: 0,
    simSeq: 10,

    pointerInsideShell: false,
    silentIdleTimer: 0,
    dwellActive: false,
    dwellStartTs: 0,
    jumpBannerTimer: 0,
    demoTimers: [],
    autoDemo: false,

    // Drag state
    pointerDown: false,
    dragging: false,
    dragFromExpanded: false,
    suppressDragClickUntil: 0,
    downSource: null, // 'standby' | 'silent' | 'expanded' | null
    pointerId: null,
    downClientX: 0,
    downClientY: 0,
    grabAlongOffset: 0,
    origDock: 'right',
    origOffset: 124,
    phase: 'idle', // 'idle' | 'rail' | 'detached'
    targetDock: 'right',
    targetOffset: 124,
    targetPerpDist: 999,
    snappedPct: null,
  };

  const phys = {
    rafId: 0,
    lastTs: 0,
    x: 0,
    y: 0,
    targetX: 0,
    targetY: 0,
    vx: 0,
    vy: 0,
    rot: 0,
    podX: 0,
    podY: 0,
    platenDeg: 0,
    platenExt: 0,
    wallOffset: 124,
    velAngleDeg: 0,
    homeAngleDeg: 0,
    trail: [],
  };

  /* =====================================================================
   *  Geometry & Monitor Helpers
   * ===================================================================== */
  function clampNum(v, lo, hi) {
    return v < lo ? lo : (v > hi ? hi : v);
  }

  function isHoriz(dock) {
    return dock === 'top' || dock === 'bottom';
  }

  function shortAngleDelta(target, current) {
    return ((target - current + 540) % 360) - 180;
  }

  function clientToWorkCoords(clientX, clientY) {
    const r = WORK.workEl.getBoundingClientRect();
    const scale = state.stageScale || 1;
    return {
      mx: (clientX - r.left) / scale,
      my: (clientY - r.top) / scale,
    };
  }

  function getMaxOffset(dock, viewName) {
    const d = DIMS[dock];
    const sz = viewName === 'expanded'
      ? d.expanded
      : (viewName === 'peek' ? { w: d.peekW, h: 150 } : (viewName === 'silent' ? d.silent : d.standby));
    return isHoriz(dock) ? Math.max(0, WORK.workW - sz.w) : Math.max(0, WORK.workH - sz.h);
  }

  function nearestEdgeWithHysteresis(mx, my, prevDock) {
    const dists = {
      right: Math.max(0, WORK.workW - mx),
      left: Math.max(0, mx),
      top: Math.max(0, my),
      bottom: Math.max(0, WORK.workH - my),
    };
    let best = prevDock;
    let bestD = Infinity;
    for (const edge of ['right', 'left', 'top', 'bottom']) {
      if (dists[edge] < bestD) {
        bestD = dists[edge];
        best = edge;
      }
    }
    if (best !== prevDock && Math.abs(dists[prevDock] - bestD) < EDGE_HYST_PX) {
      return { dock: prevDock, dist: dists[prevDock] };
    }
    return { dock: best, dist: bestD };
  }

  /* =====================================================================
   *  Notification & Tone Helpers
   * ===================================================================== */
  function unreadItems() {
    return state.items.filter((i) => !i.read);
  }

  function isCautionKind(kind) {
    return kind === 'approval' || kind === 'question';
  }

  function hasUnreadApproval() {
    return state.items.some((i) => !i.read && i.kind === 'approval');
  }

  function hasUnreadQuestion() {
    return state.items.some((i) => !i.read && i.kind === 'question');
  }

  function hasUnreadCaution() {
    return state.items.some((i) => !i.read && isCautionKind(i.kind));
  }

  function standbyCautionLabel() {
    const hasAppr = hasUnreadApproval();
    const hasQ = hasUnreadQuestion();
    if (hasAppr && !hasQ) return 'CAUTION // 待审批';
    if (!hasAppr && hasQ) return 'CAUTION // 待回答';
    return 'CAUTION // 待处理';
  }

  function kindBadgeLabel(item) {
    if (item.read) {
      if (item.kind === 'approval') return 'READ // 待审批';
      if (item.kind === 'question') return 'READ // 待回答';
      return 'READ // 已完成';
    }
    if (item.kind === 'approval') return 'CAUTION // 待审批';
    if (item.kind === 'question') return 'CAUTION // 待回答';
    return 'RI // 已完成';
  }

  function getShellTone() {
    if (state.view === 'peek') {
      const p = state.items.find((i) => i.id === state.peekItemId);
      if (p) return isCautionKind(p.kind) ? 'caution' : 'unread';
    }
    const u = unreadItems();
    if (u.length === 0) return 'standby';
    return hasUnreadCaution() ? 'caution' : 'unread';
  }

  function hazardClassForTone(tone) {
    if (tone === 'caution') return 'hazard-yellow';
    if (tone === 'unread') return 'hazard-blue';
    return 'hazard-standby';
  }

  function setHazard(node, tone) {
    if (!node) return;
    node.classList.remove('hazard-yellow', 'hazard-blue', 'hazard-standby');
    node.classList.add(hazardClassForTone(tone));
  }

  function formatCount(n) {
    return String(Math.min(99, Math.max(0, n))).padStart(2, '0');
  }

  function signalHex(tone) {
    if (tone === 'caution') return '#FFD802';
    if (tone === 'unread') return '#0098DC';
    return '#8C949A';
  }

  /* =====================================================================
   *  Responsive Stage Scaler
   * ===================================================================== */
  function updateStageScale() {
    const style = window.getComputedStyle(el.stageViewport);
    const padX = (parseFloat(style.paddingLeft) || 0) + (parseFloat(style.paddingRight) || 0);
    const availW = Math.max(280, el.stageViewport.clientWidth - padX);
    const baseW = 1060;
    const scale = Math.min(1, availW / baseW);
    state.stageScale = scale;
    el.stageScaler.style.transform = `scale(${scale.toFixed(4)})`;
    el.stageScaler.style.transformOrigin = 'top center';
    // Measure natural height after display toggles
    const rawH = el.stageScaler.scrollHeight;
    el.stageScaler.style.height = `${rawH}px`;
    el.stageViewport.style.height = `${Math.ceil(rawH * scale + 38)}px`;
  }

  /* =====================================================================
   *  FX Helpers (Shutter / Signal Wipe / Lock Reticles)
   * ===================================================================== */
  function restartClass(node, cls) {
    if (!node) return;
    node.classList.remove(cls);
    void node.offsetWidth;
    node.classList.add(cls);
  }

  function playShutterSweep(mode, targetView) {
    if (state.reducedMotion) return;
    const tone = getShellTone();
    const stroke = tone === 'caution' ? '#FFD802' : (tone === 'unread' ? '#0098DC' : '#F6540E');
    const keyline = tone === 'caution' ? 'rgba(181,142,0,0.62)' : (tone === 'unread' ? 'rgba(0,115,161,0.55)' : 'rgba(195,62,5,0.55)');
    el.shell.style.setProperty('--sw-stroke', stroke);
    el.shell.style.setProperty('--sw-keyline', keyline);

    const w = targetView === 'peek' ? DIMS[state.dock].peekW : DIMS[state.dock].expanded.w;
    const x0 = state.dock === 'left' ? -80 : (w + 60);
    const x1 = state.dock === 'left' ? (w + 80) : -120;
    el.shutter.style.setProperty('--sw-bw', mode === 'close' ? '38px' : '58px');
    el.shutter.style.setProperty('--sw-x0', `${mode === 'close' ? x1 : x0}px`);
    el.shutter.style.setProperty('--sw-x1', `${mode === 'close' ? x0 : x1}px`);
    el.shutter.style.setProperty('--sw-y0', '0px');
    el.shutter.style.setProperty('--sw-y1', '0px');
    el.shutter.style.setProperty('--sw-rot', state.dock === 'left' ? '-24deg' : '24deg');
    el.shutter.style.setProperty('--sw-dur', mode === 'close' ? '260ms' : '420ms');
    restartClass(el.shutter, 'play-sweep');

    if (mode === 'open') {
      restartClass(el.signalWipe, 'play-x');
      restartClass(el.calibReticles, 'play-lock');
    }
  }

  function showJumpBanner(item) {
    if (!item) return;
    const isCaution = isCautionKind(item.kind);
    const tier = isCaution ? 'UIA TIER 1' : 'UIA TIER 1.5';
    el.jumpBannerTag.textContent = tier;
    el.jumpBannerText.textContent = `DIRECT → /c/${item.convId} · 已滚底 · ${isCaution ? '34ms' : '52ms'}`;
    el.jumpBanner.classList.add('show');
    clearTimeout(state.jumpBannerTimer);
    state.jumpBannerTimer = window.setTimeout(() => {
      el.jumpBanner.classList.remove('show');
    }, 2400);

    // Brief ribbon inside peek
    el.peekRibbon.classList.add('show');
    window.setTimeout(() => {
      el.peekRibbon.classList.remove('show');
    }, 900);
  }

  /* =====================================================================
   *  Shell Positioning & Rendering
   * ===================================================================== */
  function ensureShellAttached() {
    if (el.shell.parentElement !== WORK.workEl) {
      WORK.workEl.appendChild(el.shell);
    }
  }

  function measurePeekHeight() {
    const p = state.items.find((i) => i.id === state.peekItemId) || state.items[0];
    if (!p) return 120;
    const extra = p.title.length > 26 || p.body.length > 44 ? 18 : 0;
    return 126 + extra;
  }

  function positionShell() {
    ensureShellAttached();
    const d = DIMS[state.dock];
    let w, h;
    if (state.view === 'silent') {
      w = d.silent.w; h = d.silent.h;
    } else if (state.view === 'standby') {
      w = d.standby.w; h = d.standby.h;
    } else if (state.view === 'peek') {
      w = d.peekW; h = measurePeekHeight();
    } else {
      w = d.expanded.w; h = d.expanded.h;
    }

    const maxAnchor = getMaxOffset(state.dock, 'standby');
    state.offset = clampNum(state.offset, 0, maxAnchor);
    const maxForView = isHoriz(state.dock) ? Math.max(0, WORK.workW - w) : Math.max(0, WORK.workH - h);
    const baseOff = (state.view === 'peek' && state.peekTempOffset !== null && !isHoriz(state.dock))
      ? state.peekTempOffset
      : state.offset;
    const visualOffset = clampNum(baseOff, 0, maxForView);
    const clamped = Math.abs(visualOffset - state.offset) > 1 && state.view === 'expanded';

    el.shell.style.width = `${w}px`;
    el.shell.style.height = `${h}px`;
    el.shell.style.left = '';
    el.shell.style.right = '';
    el.shell.style.top = '';
    el.shell.style.bottom = '';

    if (state.dock === 'right') {
      el.shell.style.right = '0px';
      el.shell.style.top = `${Math.round(visualOffset)}px`;
    } else if (state.dock === 'left') {
      el.shell.style.left = '0px';
      el.shell.style.top = `${Math.round(visualOffset)}px`;
    } else if (state.dock === 'top') {
      el.shell.style.top = '0px';
      el.shell.style.left = `${Math.round(visualOffset)}px`;
    } else {
      el.shell.style.bottom = '0px';
      el.shell.style.left = `${Math.round(visualOffset)}px`;
    }

    // Show anchor tick when expanded/peek is clamped away from saved slider anchor
    if (clamped) {
      el.expAnchorTick.style.display = 'block';
      const rel = state.offset - visualOffset;
      if (isHoriz(state.dock)) {
        el.expAnchorTick.style.left = `${clampNum(rel + d.standby.w * 0.5 - 5, 4, w - 14)}px`;
        el.expAnchorTick.style.top = state.dock === 'top' ? '-5px' : '';
        el.expAnchorTick.style.bottom = state.dock === 'bottom' ? '-5px' : '';
        el.expAnchorTick.style.right = '';
      } else {
        el.expAnchorTick.style.top = `${clampNum(rel + d.standby.h * 0.5 - 5, 4, h - 14)}px`;
        el.expAnchorTick.style.right = state.dock === 'right' ? '-5px' : '';
        el.expAnchorTick.style.left = state.dock === 'left' ? '-5px' : '';
        el.expAnchorTick.style.bottom = '';
      }
    } else {
      el.expAnchorTick.style.display = 'none';
    }
  }

  function renderExpandedList() {
    el.expList.innerHTML = '';
    if (state.items.length === 0) {
      const empty = document.createElement('div');
      empty.className = 'exp-empty';
      empty.textContent = 'STANDBY // 暂无通知记录';
      el.expList.appendChild(empty);
      return;
    }

    state.items.forEach((item, idx) => {
      const card = document.createElement('article');
      card.className = 'notif-card'
        + (isCautionKind(item.kind) ? ' is-approval' : '')
        + (item.read ? ' is-read' : '');
      card.style.animationDelay = `${Math.min(idx, 5) * 40}ms`;

      const top = document.createElement('div');
      top.className = 'nc-top';
      const badge = document.createElement('span');
      badge.textContent = kindBadgeLabel(item);
      const time = document.createElement('span');
      time.className = 'nc-time';
      time.textContent = item.time;
      const dismiss = document.createElement('button');
      dismiss.type = 'button';
      dismiss.className = 'nc-dismiss';
      dismiss.title = '忽略此通知';
      dismiss.textContent = '×';
      dismiss.addEventListener('click', (e) => {
        e.stopPropagation();
        state.items = state.items.filter((x) => x.id !== item.id);
        renderAll();
      });
      top.append(badge, time, dismiss);

      const title = document.createElement('div');
      title.className = 'nc-title';
      title.textContent = item.title;

      const body = document.createElement('div');
      body.className = 'nc-body' + (item.isCmd ? ' is-cmd' : '');
      body.textContent = item.body;

      const foot = document.createElement('div');
      foot.className = 'nc-foot';
      const logId = document.createElement('span');
      logId.textContent = `/c/${item.convId}`;
      const readBtn = document.createElement('button');
      readBtn.type = 'button';
      readBtn.className = 'nc-read-btn';
      readBtn.textContent = item.read ? '↺ 未读' : '✓ 已读';
      readBtn.addEventListener('click', (e) => {
        e.stopPropagation();
        item.read = !item.read;
        renderAll();
      });
      foot.append(logId, readBtn);

      card.addEventListener('click', () => {
        if (state.autoJump) {
          showJumpBanner(item);
        }
        item.read = true;
        renderAll();
      });

      card.append(top, title, body, foot);
      el.expList.appendChild(card);
    });
  }

  function renderAll() {
    const tone = getShellTone();
    const horiz = isHoriz(state.dock);
    const unread = unreadItems();
    const countStr = formatCount(unread.length);

    el.shell.dataset.dock = state.dock;
    el.shell.dataset.state = state.view;
    el.shell.dataset.tone = tone;
    el.root.dataset.concept = state.concept;
    el.carrierHwnd.dataset.concept = state.concept;
    el.carrierHwnd.dataset.tone = tone;
    el.edgePreview.dataset.concept = state.concept;
    el.edgePreview.dataset.tone = tone;
    el.edgeLiveSlider.dataset.tone = tone;

    // Standby orientation
    el.standbyV.style.display = horiz ? 'none' : 'flex';
    el.standbyH.style.display = horiz ? 'flex' : 'none';
    el.sbVCount.textContent = countStr;
    el.sbHCount.textContent = countStr;
    el.sbVCode.textContent = tone === 'caution' ? 'CAU' : (tone === 'unread' ? 'NEW' : 'RDY');
    el.sbHLabel.textContent = tone === 'caution' ? standbyCautionLabel() : (tone === 'unread' ? 'RI // 有新完成' : 'STANDBY // 待机');
    el.sbVChev.textContent = CHEV_OPEN[state.dock];
    el.sbHChev.textContent = CHEV_OPEN[state.dock];
    setHazard(el.sbVHz, tone);
    setHazard(el.sbHHz, tone);

    // Peek
    const pItem = state.items.find((i) => i.id === state.peekItemId) || state.items[0];
    if (pItem) {
      el.peekCode.textContent = pItem.kind === 'approval'
        ? 'CAUTION // 待审批'
        : (pItem.kind === 'question' ? 'CAUTION // 待回答' : 'RI // 已完成');
      el.peekTime.textContent = pItem.time;
      el.peekTitle.textContent = pItem.title;
      el.peekText.textContent = pItem.body;
      el.peekText.classList.toggle('is-cmd', Boolean(pItem.isCmd));
      el.peekExpandBtn.textContent = `展开全部 (${state.items.length}) ▸`;
      el.peekTimerPill.textContent = state.peekAutoHide ? `${(state.peekRemainingMs / 1000).toFixed(1)}s` : 'PIN';
      el.peekProgressFill.style.width = state.peekAutoHide
        ? `${Math.max(0, Math.min(100, (state.peekRemainingMs / PEEK_DURATION_MS) * 100))}%`
        : '100%';
    }
    setHazard(el.peekHazard, tone);

    // Expanded header + toolbar + list
    el.expCollapseArrow.textContent = CHEV_CLOSE[state.dock];
    el.expBayNum.textContent = countStr;
    el.expBayLabel.textContent = tone === 'caution' ? 'CAUTION' : (tone === 'unread' ? 'UNREAD' : 'STANDBY');
    setHazard(el.expBayHazard, tone);
    el.btnAutoJump.classList.toggle('is-on', state.autoJump);
    el.btnPeekAutoHide.classList.toggle('is-on', state.peekAutoHide);
    el.expFooterMeta.textContent = `SYNC OK · DOCK:${DOCK_CODE[state.dock]}`;
    renderExpandedList();

    // Update control button states
    document.querySelectorAll('button[data-concept]').forEach((b) => {
      b.classList.toggle('active', b.dataset.concept === state.concept);
    });
    document.querySelectorAll('[data-style-card]').forEach((c) => {
      c.classList.toggle('active', c.dataset.styleCard === state.concept);
    });

    // Edge live slider sync (Concept C)
    el.epSbVCount.textContent = countStr;
    el.epSbHCount.textContent = countStr;
    el.epSbVCode.textContent = el.sbVCode.textContent;
    el.epSbHLabel.textContent = el.sbHLabel.textContent;
    el.epSbVChev.textContent = CHEV_OPEN[state.dock];
    el.epSbHChev.textContent = CHEV_OPEN[state.dock];
    setHazard(el.epSbVHz, tone);
    setHazard(el.epSbHHz, tone);

    // Carrier hazard stripes & counts
    el.morphCount.textContent = countStr;
    el.morphCode.textContent = el.sbVCode.textContent;
    setHazard(el.morphHz, tone);
    setHazard(el.platenHzTop, tone);
    setHazard(el.platenHzBot, tone);
    setHazard(el.beaconHz, tone);

    positionShell();
    updateTelemetry();
    syncMiniMaps(state.dock);
  }

  function updateTelemetry() {
    const dock = state.phase === 'idle' ? state.dock : state.targetDock;
    const off = state.phase === 'idle' ? state.offset : state.targetOffset;
    const axis = isHoriz(dock) ? 'X' : 'Y';

    el.telePhase.textContent = state.autoDemo ? 'AUTO-DEMO' : state.phase.toUpperCase();
    el.telePhasePill.classList.toggle('is-rail', state.phase === 'rail');
    el.telePhasePill.classList.toggle('is-detached', state.phase === 'detached');
    el.teleView.textContent = state.view.toUpperCase();
    el.teleDock.textContent = `${DOCK_CODE[dock]} · ${axis}:${Math.round(off)}`;
    el.teleStyle.textContent = STYLE_META[state.concept].label;
  }

  function syncMiniMaps(dock) {
    [el.miniMorph, el.miniPlaten, el.miniBeacon].forEach((box) => {
      if (!box) return;
      const singleScr = box.querySelector('.mini-single-wrap .mini-scr');
      if (singleScr) {
        singleScr.classList.add('is-target');
        singleScr.dataset.edge = dock;
      }
    });
  }

  /* =====================================================================
   *  View State Transitions & Peek Timer
   * ===================================================================== */
  function scheduleSilentReturnIfIdle() {
    clearTimeout(state.silentIdleTimer);
    if (unreadItems().length === 0 && state.view === 'standby' && !state.pointerInsideShell && !state.dragging && !state.autoDemo) {
      state.silentIdleTimer = window.setTimeout(() => {
        if (unreadItems().length === 0 && state.view === 'standby' && !state.pointerInsideShell && !state.dragging) {
          setView('silent');
        }
      }, SILENT_RETURN_GRACE_MS);
    }
  }

  function cancelSilentDwell() {
    state.dwellActive = false;
    state.dwellStartTs = 0;
    if (el.silentDwellBar) el.silentDwellBar.style.width = '0%';
  }

  function setView(nextView) {
    const prev = state.view;
    if (prev === nextView) return;
    cancelSilentDwell();
    if (nextView !== 'peek') {
      state.peekTempOffset = null;
      state.peekDblClickGuard = null;
    }
    state.view = nextView;
    if (nextView === 'peek') {
      state.peekRemainingMs = PEEK_DURATION_MS;
      state.peekLastTs = performance.now();
    }
    renderAll();
    if (nextView === 'expanded' || nextView === 'peek') {
      playShutterSweep('open', nextView);
    } else if (prev === 'expanded' || prev === 'peek') {
      playShutterSweep('close', prev);
    }
    scheduleSilentReturnIfIdle();
    ensureAnimLoop();
  }

  function injectNotification(kind, forcePeek = false) {
    const pool = SIM_POOL[kind] || SIM_POOL.finished;
    const tpl = pool[state.simSeq % pool.length];
    state.simSeq += 1;
    const item = {
      id: `sim-${state.simSeq}`,
      convId: tpl.convId,
      kind,
      title: tpl.title,
      body: tpl.body,
      isCmd: tpl.isCmd,
      time: '刚刚',
      read: false,
    };
    state.items.unshift(item);
    if (state.items.length > 24) state.items.pop();
    state.peekItemId = item.id;
    state.peekRemainingMs = PEEK_DURATION_MS;
    state.peekLastTs = performance.now();
    if (!forcePeek && state.view === 'expanded') {
      renderAll();
    } else {
      state.view = 'peek';
      renderAll();
      playShutterSweep('open', 'peek');
    }
    ensureAnimLoop();
  }

  function setConcept(concept) {
    if (!STYLE_META[concept]) return;
    state.concept = concept;
    renderAll();
  }

  /* =====================================================================
   *  Stage-A Rail Overlays & Stage-B Carrier Physics
   * ===================================================================== */
  function hideAllDragOverlays() {
    el.dragRail.style.display = 'none';
    el.tensionBridge.style.display = 'none';
    el.clampStop.style.display = 'none';
    el.coordTag.style.display = 'none';
    el.edgePreview.style.display = 'none';
    el.carrierHwnd.style.display = 'none';
    el.shell.classList.remove('is-dragging', 'is-dragging-rail');
  }

  function ensureOverlaysAttached() {
    const overlays = [el.dragRail, el.tensionBridge, el.clampStop, el.coordTag, el.edgePreview];
    for (const node of overlays) {
      if (node.parentElement !== WORK.workEl) {
        WORK.workEl.appendChild(node);
      }
    }
  }

  function updateStageARail(dock, offset, perpDist, snappedPct) {
    ensureOverlaysAttached();
    el.edgePreview.style.display = 'none';
    el.carrierHwnd.style.display = 'none';
    el.shell.classList.remove('is-dragging');
    el.shell.classList.add('is-dragging-rail');

    const d = DIMS[dock];
    const sz = state.view === 'silent' ? d.silent : d.standby;
    const maxOff = getMaxOffset(dock, state.view);
    const horiz = isHoriz(dock);
    const axisLen = horiz ? sz.w : sz.h;
    const railSpan = Math.min(horiz ? WORK.workW : WORK.workH, axisLen + 144);
    const railStart = clampNum(offset + axisLen * 0.5 - railSpan * 0.5, 0, (horiz ? WORK.workW : WORK.workH) - railSpan);

    el.dragRail.style.display = 'block';
    el.dragRail.style.left = '';
    el.dragRail.style.right = '';
    el.dragRail.style.top = '';
    el.dragRail.style.bottom = '';

    if (!horiz) {
      el.dragRail.style.width = '10px';
      el.dragRail.style.height = `${railSpan}px`;
      el.dragRail.style.top = `${railStart}px`;
      el.dragRail.style[dock === 'right' ? 'right' : 'left'] = '0px';
      el.dragRailActive.style.cssText = `left:0;right:0;top:${offset - railStart}px;height:${sz.h}px;`;
      [25, 50, 75].forEach((pct, idx) => {
        const node = [el.n25, el.n50, el.n75][idx];
        const y = maxOff * (pct / 100) + sz.h * 0.5 - railStart;
        const active = snappedPct === pct;
        node.style.cssText = `display:block;top:${y - 4}px;${dock === 'right' ? 'left:-6px;border-left:5px solid ' + (active ? '#FFD802' : '#0098DC') : 'right:-6px;border-right:5px solid ' + (active ? '#FFD802' : '#0098DC')};border-top:4px solid transparent;border-bottom:4px solid transparent;`;
      });
    } else {
      el.dragRail.style.height = '10px';
      el.dragRail.style.width = `${railSpan}px`;
      el.dragRail.style.left = `${railStart}px`;
      el.dragRail.style[dock === 'top' ? 'top' : 'bottom'] = '0px';
      el.dragRailActive.style.cssText = `top:0;bottom:0;left:${offset - railStart}px;width:${sz.w}px;`;
      [25, 50, 75].forEach((pct, idx) => {
        const node = [el.n25, el.n50, el.n75][idx];
        const x = maxOff * (pct / 100) + sz.w * 0.5 - railStart;
        const active = snappedPct === pct;
        node.style.cssText = `display:block;left:${x - 4}px;${dock === 'top' ? 'bottom:-6px;border-top:5px solid ' + (active ? '#FFD802' : '#0098DC') : 'top:-6px;border-bottom:5px solid ' + (active ? '#FFD802' : '#0098DC')};border-left:4px solid transparent;border-right:4px solid transparent;`;
      });
    }

    // Tension bridge when pulling away
    const pullRatio = clampNum(perpDist / DETACH_PX, 0, 1);
    if (pullRatio > 0.16) {
      el.tensionBridge.style.display = 'block';
      el.tensionBridge.classList.toggle('is-hot', pullRatio > 0.75);
      el.tensionBridge.style.width = `${Math.max(8, Math.round(perpDist))}px`;
      if (dock === 'right') {
        el.tensionBridge.style.left = `${WORK.workW - perpDist}px`;
        el.tensionBridge.style.top = `${offset + sz.h * 0.5}px`;
        el.tensionBridge.style.transform = 'rotate(0deg)';
      } else if (dock === 'left') {
        el.tensionBridge.style.left = '0px';
        el.tensionBridge.style.top = `${offset + sz.h * 0.5}px`;
        el.tensionBridge.style.transform = 'rotate(0deg)';
      } else if (dock === 'top') {
        el.tensionBridge.style.left = `${offset + sz.w * 0.5}px`;
        el.tensionBridge.style.top = '0px';
        el.tensionBridge.style.transform = 'rotate(90deg)';
      } else {
        el.tensionBridge.style.left = `${offset + sz.w * 0.5}px`;
        el.tensionBridge.style.top = `${WORK.workH}px`;
        el.tensionBridge.style.transform = 'rotate(-90deg)';
      }
    } else {
      el.tensionBridge.style.display = 'none';
    }

    // Coord badge
    el.coordTag.style.display = 'inline-flex';
    const offNum = Math.round(offset);
    el.coordText.textContent = `DOCK:${DOCK_CODE[dock]} · ${horiz ? 'X' : 'Y'}:${offNum}`;
    el.coordSnap.textContent = snappedPct ? `SNAP ${snappedPct}%` : '';
    el.coordTag.style.left = '';
    el.coordTag.style.right = '';
    el.coordTag.style.top = '';
    el.coordTag.style.bottom = '';
    if (dock === 'right') {
      el.coordTag.style.right = `${sz.w + 14 + Math.round(pullRatio * 12)}px`;
      el.coordTag.style.top = `${clampNum(offset + sz.h * 0.5 - 12, 8, WORK.workH - 32)}px`;
    } else if (dock === 'left') {
      el.coordTag.style.left = `${sz.w + 14 + Math.round(pullRatio * 12)}px`;
      el.coordTag.style.top = `${clampNum(offset + sz.h * 0.5 - 12, 8, WORK.workH - 32)}px`;
    } else if (dock === 'top') {
      el.coordTag.style.top = `${sz.h + 14 + Math.round(pullRatio * 12)}px`;
      el.coordTag.style.left = `${clampNum(offset + 6, 8, WORK.workW - 180)}px`;
    } else {
      el.coordTag.style.bottom = `${sz.h + 14 + Math.round(pullRatio * 12)}px`;
      el.coordTag.style.left = `${clampNum(offset + 6, 8, WORK.workW - 180)}px`;
    }
  }

  function updateStageBPreviewAndCarrier(dock, offset, perpDist, speed) {
    ensureOverlaysAttached();
    el.dragRail.style.display = 'none';
    el.tensionBridge.style.display = 'none';
    el.clampStop.style.display = 'none';
    el.coordTag.style.display = 'none';
    el.shell.classList.remove('is-dragging-rail');
    el.shell.classList.add('is-dragging');

    const meta = STYLE_META[state.concept];
    const horiz = isHoriz(dock);
    const pw = horiz ? meta.ewH : meta.ewV;
    const ph = horiz ? meta.ehH : meta.ehV;
    const maxOff = getMaxOffset(dock, 'standby');
    const sbSz = DIMS[dock].standby;
    const center = clampNum(offset, 0, maxOff) + (horiz ? sbSz.w : sbSz.h) * 0.5;
    const previewPos = horiz
      ? clampNum(center - pw * 0.5, 0, WORK.workW - pw)
      : clampNum(center - ph * 0.5, 0, WORK.workH - ph);
    const offNum = Math.round(offset);
    const prox = perpDist < 150;

    el.edgePreview.style.display = 'block';
    el.edgePreview.dataset.dock = dock;
    el.edgePreview.dataset.prox = prox ? 'true' : 'false';
    el.edgePreview.style.width = `${pw}px`;
    el.edgePreview.style.height = `${ph}px`;
    el.edgePreview.style.left = '';
    el.edgePreview.style.right = '';
    el.edgePreview.style.top = '';
    el.edgePreview.style.bottom = '';
    if (dock === 'right') {
      el.edgePreview.style.right = '0px';
      el.edgePreview.style.top = `${Math.round(previewPos)}px`;
    } else if (dock === 'left') {
      el.edgePreview.style.left = '0px';
      el.edgePreview.style.top = `${Math.round(previewPos)}px`;
    } else if (dock === 'top') {
      el.edgePreview.style.top = '0px';
      el.edgePreview.style.left = `${Math.round(previewPos)}px`;
    } else {
      el.edgePreview.style.bottom = '0px';
      el.edgePreview.style.left = `${Math.round(previewPos)}px`;
    }

    el.edgeLiveSlider.dataset.dock = dock;
    const labelTxt = `${DOCK_CODE[dock]}<br>${DOCK_ARROW[dock]}<br>${offNum}`;
    el.epSocketTxt.innerHTML = `SLOT:${labelTxt}`;
    el.epCaliperTxt.innerHTML = `DOCK:${labelTxt}`;
    el.epLiveTab.textContent = `PRE-DOCK · ${horiz ? 'X' : 'Y'}:${offNum}`;

    // Position floating carrier visually centered on pointer, scaled by stageScale
    const scale = state.stageScale || 1;
    el.carrierHwnd.style.display = 'block';
    el.carrierHwnd.style.transform = `translate(${phys.x.toFixed(1)}px, ${phys.y.toFixed(1)}px) translate(-50%, -50%) scale(${scale.toFixed(4)})`;

    // Speed lines
    const speedNorm = clampNum((speed - 4) / 26, 0, 1);
    el.carSpeedlines.style.opacity = state.reducedMotion ? '0' : `${(speedNorm * 0.72).toFixed(2)}`;
    if (speedNorm > 0.05) {
      const ang = Math.atan2(-phys.vy, -phys.vx) * 180 / Math.PI;
      const len = 18 + speedNorm * 28;
      el.carSl1.style.cssText = `width:${len}px;transform:translate(0,-10px) rotate(${ang}deg) translateX(62px);`;
      el.carSl2.style.cssText = `width:${len * 0.75}px;transform:translate(0,0px) rotate(${ang}deg) translateX(70px);`;
      el.carSl3.style.cssText = `width:${len * 0.9}px;transform:translate(0,10px) rotate(${ang}deg) translateX(62px);`;
    }

    syncMiniMaps(dock);

    // Concept A: MORPH-HULL
    if (state.concept === 'morph') {
      el.morphHull.dataset.dock = dock;
      el.morphG1.dataset.dock = dock;
      el.morphG2.dataset.dock = dock;
      el.morphChev.textContent = DOCK_ARROW[dock];
      el.morphPodTop.textContent = `DOCK · ${prox ? 'LOCK' : 'MATE'}`;
      el.morphPodDir.textContent = DOCK_CODE[dock];
      el.morphPodPos.textContent = `${horiz ? 'X' : 'Y'}:${offNum}`;

      let hx = 0, hy = 0, px = 0, py = 0;
      if (dock === 'right')      { hx = 46;  hy = 0;   px = -38; py = 0; }
      else if (dock === 'left')  { hx = -46; hy = 0;   px = 38;  py = 0; }
      else if (dock === 'top')   { hx = 0;   hy = -34; px = 0;   py = 24; }
      else                       { hx = 0;   hy = 34;  px = 0;   py = -24; }

      phys.podX += (px - phys.podX) * 0.22;
      phys.podY += (py - phys.podY) * 0.22;
      const tilt = state.reducedMotion ? 0 : clampNum(phys.vx * 0.14, -7, 7);
      el.morphHull.style.transform = `translate(calc(-50% + ${hx}px), calc(-50% + ${hy}px)) rotate(${tilt.toFixed(1)}deg)`;
      el.morphPod.style.transform = `translate(calc(-50% + ${phys.podX.toFixed(1)}px), calc(-50% + ${phys.podY.toFixed(1)}px))`;

      const sx = 124 + hx * 0.65;
      const sy = 108 + hy * 0.65;
      const ex = 124 + phys.podX;
      const ey = 108 + phys.podY;
      el.morphStrutLine.setAttribute('points', `${sx.toFixed(1)},${sy.toFixed(1)} ${((sx + ex) * 0.5).toFixed(1)},${sy.toFixed(1)} ${ex.toFixed(1)},${ey.toFixed(1)}`);
      el.morphJointHull.setAttribute('x', (sx - 2.5).toFixed(1));
      el.morphJointHull.setAttribute('y', (sy - 2.5).toFixed(1));
      el.morphJointPod.setAttribute('x', (ex - 2.5).toFixed(1));
      el.morphJointPod.setAttribute('y', (ey - 2.5).toFixed(1));

      if (phys.trail.length >= 2 && !state.reducedMotion && speedNorm > 0.1) {
        const g1 = phys.trail[phys.trail.length - 1];
        const g2 = phys.trail[0];
        el.morphG1.style.opacity = `${(speedNorm * 0.34).toFixed(2)}`;
        el.morphG1.style.transform = `translate(calc(-50% + ${(hx + (g1.x - phys.x) * 0.35).toFixed(1)}px), calc(-50% + ${(hy + (g1.y - phys.y) * 0.35).toFixed(1)}px))`;
        el.morphG2.style.opacity = `${(speedNorm * 0.18).toFixed(2)}`;
        el.morphG2.style.transform = `translate(calc(-50% + ${(hx + (g2.x - phys.x) * 0.6).toFixed(1)}px), calc(-50% + ${(hy + (g2.y - phys.y) * 0.6).toFixed(1)}px))`;
      } else {
        el.morphG1.style.opacity = '0';
        el.morphG2.style.opacity = '0';
      }
    } else if (state.concept === 'platen') {
      // Concept B: GYRO-PLATEN
      const targetDeg = PLATEN_DEG[dock];
      phys.platenDeg += shortAngleDelta(targetDeg, phys.platenDeg) * 0.24;
      const targetExt = prox ? 10 : 0;
      phys.platenExt += (targetExt - phys.platenExt) * 0.25;
      el.platenOrbit.style.transform = `rotate(${phys.platenDeg.toFixed(1)}deg)`;
      el.platenShoe.style.left = `${(60 + phys.platenExt).toFixed(1)}px`;
      el.platenS1.style.width = `${(18 + phys.platenExt).toFixed(1)}px`;
      el.platenS2.style.width = `${(18 + phys.platenExt).toFixed(1)}px`;
      el.octTopTxt.textContent = `TARGET ${DOCK_ARROW[dock]} DOCK:${DOCK_CODE[dock]}`;
      el.octBotTxt.textContent = `${horiz ? 'X' : 'Y'} : ${offNum}`;

      if (phys.trail.length >= 2 && !state.reducedMotion && speedNorm > 0.12) {
        const g1 = phys.trail[phys.trail.length - 1];
        const g2 = phys.trail[0];
        el.octG1.style.opacity = `${(speedNorm * 0.3).toFixed(2)}`;
        el.octG1.style.transform = `translate(calc(-50% + ${((g1.x - phys.x) * 0.35).toFixed(1)}px), calc(-50% + ${((g1.y - phys.y) * 0.35).toFixed(1)}px))`;
        el.octG2.style.opacity = `${(speedNorm * 0.16).toFixed(2)}`;
        el.octG2.style.transform = `translate(calc(-50% + ${((g2.x - phys.x) * 0.6).toFixed(1)}px), calc(-50% + ${((g2.y - phys.y) * 0.6).toFixed(1)}px))`;
      } else {
        el.octG1.style.opacity = '0';
        el.octG2.style.opacity = '0';
      }
    } else {
      // Concept C: VECTOR-BEACON
      el.beaconTopTxt.textContent = `BEACON · ${prox ? 'LOCK' : 'LINK'}`;
      el.beaconDirChip.textContent = DOCK_CODE[dock];
      el.beaconPosTxt.textContent = `${horiz ? 'X' : 'Y'}:${offNum}`;

      if (speed > 0.8) {
        const vDeg = Math.atan2(phys.vy, phys.vx) * 180 / Math.PI;
        phys.velAngleDeg += shortAngleDelta(vDeg, phys.velAngleDeg) * 0.28;
      }
      el.beaconFlightGroup.setAttribute('opacity', speedNorm > 0.08 && !state.reducedMotion ? '1' : '0.35');
      el.beaconFlightGroup.setAttribute('transform', `rotate(${phys.velAngleDeg.toFixed(1)})`);
      el.beaconGhost1.setAttribute('opacity', !state.reducedMotion && speedNorm > 0.2 ? `${(speedNorm * 0.45).toFixed(2)}` : '0');
      el.beaconGhost1.setAttribute('transform', `rotate(${phys.velAngleDeg.toFixed(1)}) translate(-10,0)`);
      el.beaconGhost2.setAttribute('opacity', !state.reducedMotion && speedNorm > 0.35 ? `${(speedNorm * 0.28).toFixed(2)}` : '0');
      el.beaconGhost2.setAttribute('transform', `rotate(${phys.velAngleDeg.toFixed(1)}) translate(-20,0)`);

      const r = WORK.workEl.getBoundingClientRect();
      const targetScreenX = dock === 'right' ? r.right : (dock === 'left' ? r.left : r.left + previewPos * scale + pw * 0.5 * scale);
      const targetScreenY = dock === 'bottom' ? r.bottom : (dock === 'top' ? r.top : r.top + previewPos * scale + ph * 0.5 * scale);
      const hDeg = Math.atan2(targetScreenY - phys.y, targetScreenX - phys.x) * 180 / Math.PI;
      phys.homeAngleDeg += shortAngleDelta(hDeg, phys.homeAngleDeg) * 0.3;
      el.beaconHomingGroup.setAttribute('opacity', '1');
      el.beaconHomingGroup.setAttribute('transform', `rotate(${phys.homeAngleDeg.toFixed(1)}) translate(74, 0)`);
    }
  }

  function processDragTarget(clientX, clientY) {
    phys.targetX = clientX;
    phys.targetY = clientY;
    const rect = WORK.workEl.getBoundingClientRect();
    const { mx, my } = clientToWorkCoords(clientX, clientY);
    const scale = state.stageScale || 1;
    const origDist = state.origDock === 'right'
      ? Math.max(0, (rect.right - clientX) / scale)
      : state.origDock === 'left'
        ? Math.max(0, (clientX - rect.left) / scale)
        : state.origDock === 'top'
          ? Math.max(0, (clientY - rect.top) / scale)
          : Math.max(0, (rect.bottom - clientY) / scale);

    if (state.phase === 'rail' && origDist >= DETACH_PX) {
      state.phase = 'detached';
      phys.x = clientX;
      phys.y = clientY;
      phys.trail = [];
    } else if (state.phase === 'detached' && origDist < REATTACH_PX) {
      state.phase = 'rail';
    }

    if (state.phase === 'rail') {
      const horiz = isHoriz(state.origDock);
      const maxOff = getMaxOffset(state.origDock, state.view);
      let raw = (horiz ? mx : my) - state.grabAlongOffset;
      raw = clampNum(raw, 0, maxOff);
      let snapped = null;
      if (maxOff > 40) {
        for (const pct of [25, 50, 75]) {
          const mark = maxOff * (pct / 100);
          if (Math.abs(raw - mark) <= MAGNET_PX) {
            raw = Math.round(mark);
            snapped = pct;
            break;
          }
        }
      }
      state.targetDock = state.origDock;
      state.targetOffset = Math.round(raw);
      state.targetPerpDist = origDist;
      state.snappedPct = snapped;
      state.dock = state.origDock;
      state.offset = state.targetOffset;
      positionShell();
      updateStageARail(state.origDock, state.targetOffset, origDist, snapped);
    } else if (state.phase === 'detached') {
      const res = nearestEdgeWithHysteresis(mx, my, state.targetDock);
      const horiz = isHoriz(res.dock);
      const sbSz = DIMS[res.dock].standby;
      const maxOff = getMaxOffset(res.dock, 'standby');
      const rawOff = clampNum((horiz ? mx - sbSz.w * 0.5 : my - sbSz.h * 0.5), 0, maxOff);
      state.targetDock = res.dock;
      state.targetOffset = Math.round(rawOff);
      state.targetPerpDist = res.dist;
      state.snappedPct = null;
    }

    updateTelemetry();
    ensureAnimLoop();
  }

  function finishDrag(commit) {
    if (!state.dragging) return;
    const restoreExpanded = state.dragFromExpanded;
    state.dragFromExpanded = false;
    state.suppressDragClickUntil = performance.now() + 80;
    if (commit) {
      state.dock = state.targetDock;
      state.offset = state.targetOffset;
    } else {
      state.dock = state.origDock;
      state.offset = state.origOffset;
    }
    if (state.pointerId !== null) {
      try { el.shell.releasePointerCapture(state.pointerId); } catch (_) {}
    }
    state.dragging = false;
    state.pointerDown = false;
    state.downSource = null;
    state.pointerId = null;
    state.phase = 'idle';
    document.body.classList.remove('is-dragging-cursor');
    hideAllDragOverlays();
    if (restoreExpanded) {
      state.view = 'expanded';
    }
    renderAll();
    if (restoreExpanded) {
      if (commit) {
        playShutterSweep('open', 'expanded');
      }
    } else {
      if (commit) {
        restartClass(el.calibReticles, 'play-lock');
      }
      scheduleSilentReturnIfIdle();
    }
  }

  /* =====================================================================
   *  On-Demand Animation Loop (Stops When Idle)
   * ===================================================================== */
  function ensureAnimLoop() {
    if (phys.rafId) return;
    phys.lastTs = performance.now();
    phys.rafId = window.requestAnimationFrame(animTick);
  }

  function animTick(now) {
    phys.rafId = 0;
    const dt = Math.min(48, Math.max(8, now - phys.lastTs));
    phys.lastTs = now;
    let keepRunning = false;

    // 1. Peek auto-hide countdown
    if (state.view === 'peek' && state.peekAutoHide && !state.peekHoverHold && !state.dragging) {
      state.peekRemainingMs -= dt;
      if (state.peekRemainingMs <= 0) {
        state.peekRemainingMs = 0;
        setView(unreadItems().length > 0 ? 'standby' : 'silent');
      } else {
        el.peekTimerPill.textContent = `${(state.peekRemainingMs / 1000).toFixed(1)}s`;
        el.peekProgressFill.style.width = `${(state.peekRemainingMs / PEEK_DURATION_MS) * 100}%`;
        keepRunning = true;
      }
    }

    // 1.5 Top-edge silent anti-accidental-trigger dwell
    if (state.dwellActive && state.view === 'silent' && state.dock === 'top' && !state.dragging) {
      const elapsed = now - state.dwellStartTs;
      if (elapsed >= TOP_DWELL_MS) {
        cancelSilentDwell();
        setView('standby');
      } else {
        el.silentDwellBar.style.width = `${Math.min(100, (elapsed / TOP_DWELL_MS) * 100)}%`;
        keepRunning = true;
      }
    }

    // 2. Stage-B detached carrier physics
    if (state.dragging && state.phase === 'detached') {
      const k = state.reducedMotion ? 1 : 0.42;
      const nx = phys.x + (phys.targetX - phys.x) * k;
      const ny = phys.y + (phys.targetY - phys.y) * k;
      phys.vx = nx - phys.x;
      phys.vy = ny - phys.y;
      phys.x = nx;
      phys.y = ny;
      const speed = Math.hypot(phys.vx, phys.vy);
      phys.trail.push({ x: phys.x, y: phys.y });
      if (phys.trail.length > 6) phys.trail.shift();

      const targetMon = WORK;
      updateStageBPreviewAndCarrier(state.targetDock, state.targetOffset, state.targetPerpDist, speed);
      keepRunning = true;
    }

    if (keepRunning) {
      phys.rafId = window.requestAnimationFrame(animTick);
    }
  }

  /* =====================================================================
   *  Guided Auto-Demo Tour
   * ===================================================================== */
  function stopAutoDemo() {
    if (!state.autoDemo) return;
    state.autoDemo = false;
    state.demoTimers.forEach((id) => window.clearTimeout(id));
    state.demoTimers = [];
    el.btnAutoDemo.classList.remove('active');
    el.btnAutoDemo.textContent = '▶ 自动演示';
    if (state.dragging) finishDrag(false);
    updateTelemetry();
  }

  function demoAt(ms, fn) {
    const id = window.setTimeout(() => {
      if (state.autoDemo) fn();
    }, ms);
    state.demoTimers.push(id);
  }

  function startAutoDemo() {
    if (state.autoDemo) {
      stopAutoDemo();
      return;
    }
    state.autoDemo = true;
    el.btnAutoDemo.classList.add('active');
    el.btnAutoDemo.textContent = '■ 停止演示';
    updateTelemetry();

    // 1. Trigger approval peek
    injectNotification('approval', true);

    // 2. Expand panel
    demoAt(1900, () => setView('expanded'));

    // 3. Collapse back to standby
    demoAt(3900, () => setView('standby'));

    // 4. Scripted drag along rail -> detach -> fly to another edge -> snap dock
    demoAt(4500, () => {
      const r = WORK.workEl.getBoundingClientRect();
      const scale = state.stageScale || 1;
      const startDock = state.dock;
      const targetDock = startDock === 'right' ? 'bottom' : (startDock === 'bottom' ? 'left' : 'right');
      const sx = startDock === 'right' ? r.right - 16 * scale : (startDock === 'left' ? r.left + 16 * scale : r.left + (state.offset + 90) * scale);
      const sy = startDock === 'bottom' ? r.bottom - 14 * scale : (startDock === 'top' ? r.top + 14 * scale : r.top + (state.offset + 60) * scale);

      state.origDock = startDock;
      state.origOffset = state.offset;
      state.dragging = true;
      state.phase = 'rail';
      state.grabAlongOffset = isHoriz(startDock) ? 90 : 60;
      phys.x = sx;
      phys.y = sy;

      const ex = targetDock === 'right' ? r.right - 24 * scale : (targetDock === 'left' ? r.left + 24 * scale : r.left + r.width * 0.5);
      const ey = targetDock === 'bottom' ? r.bottom - 20 * scale : (targetDock === 'top' ? r.top + 20 * scale : r.top + r.height * 0.44);
      const steps = 38;
      for (let i = 1; i <= steps; i++) {
        demoAt(i * 32, () => {
          const t = i / steps;
          const ease = 1 - Math.pow(1 - t, 3);
          const arc = Math.sin(t * Math.PI) * 90 * scale;
          const cx = sx + (ex - sx) * ease;
          const cy = sy + (ey - sy) * ease - arc * 0.45;
          processDragTarget(cx, cy);
        });
      }
      demoAt(steps * 32 + 240, () => {
        finishDrag(true);
        stopAutoDemo();
      });
    });
  }

  /* =====================================================================
   *  Event Listeners
   * ===================================================================== */
  function beginDragPointer(e, source) {
    if (e.button !== 0) return;
    stopAutoDemo();
    cancelSilentDwell();
    const { mx, my } = clientToWorkCoords(e.clientX, e.clientY);
    state.pointerDown = true;
    state.dragging = false;
    state.downSource = source;
    state.pointerId = e.pointerId;
    state.downClientX = e.clientX;
    state.downClientY = e.clientY;
    state.origDock = state.dock;
    state.origOffset = state.offset;
    state.targetDock = state.dock;
    state.targetOffset = state.offset;
    const sz = state.view === 'silent' ? DIMS[state.dock].silent : DIMS[state.dock].standby;
    if (source === 'expanded') {
      state.grabAlongOffset = (isHoriz(state.dock) ? sz.w : sz.h) * 0.5;
    } else {
      state.grabAlongOffset = clampNum((isHoriz(state.dock) ? mx : my) - state.offset, 0, isHoriz(state.dock) ? sz.w : sz.h);
    }
  }

  el.standbyView.addEventListener('pointerdown', (e) => beginDragPointer(e, 'standby'));
  el.silentView.addEventListener('pointerdown', (e) => beginDragPointer(e, 'silent'));
  el.expHeader.addEventListener('pointerdown', (e) => beginDragPointer(e, 'expanded'));

  function computeAlignedPeekOffset(clickY) {
    if (isHoriz(state.dock)) return null;
    const peekH = measurePeekHeight();
    const maxTop = Math.max(0, WORK.workH - peekH);
    const defaultTop = clampNum(state.offset, 0, maxTop);
    const bodyTopRel = 32;
    const bodyBotRel = Math.max(bodyTopRel + 16, peekH - 34);
    const margin = clampNum((bodyBotRel - bodyTopRel) * 0.2, 4, 10);
    const relClick = clickY - defaultTop;
    if (relClick >= bodyTopRel + margin && relClick <= bodyBotRel - margin) {
      return null;
    }
    const target = clampNum(clickY - (bodyTopRel + bodyBotRel) * 0.5, 0, maxTop);
    return Math.abs(target - defaultTop) < 1 ? null : Math.round(target);
  }

  function isPeekDblClickGuardActive(clientX, clientY) {
    const g = state.peekDblClickGuard;
    if (!g || state.view !== 'peek') return false;
    if (performance.now() - g.at > 500) {
      state.peekDblClickGuard = null;
      return false;
    }
    if (Math.hypot(clientX - g.x, clientY - g.y) > 6) {
      state.peekDblClickGuard = null;
      return false;
    }
    return true;
  }

  function performPeekJump() {
    const item = state.items.find((i) => i.id === state.peekItemId);
    if (item) {
      if (state.autoJump) showJumpBanner(item);
      item.read = true;
    }
    state.peekDblClickGuard = null;
    renderAll();
    setView(unreadItems().length > 0 ? 'standby' : 'silent');
  }

  function openSingleUnreadPeek(item, clientX, clientY) {
    state.peekItemId = item.id;
    const { my } = clientToWorkCoords(clientX, clientY);
    state.peekTempOffset = computeAlignedPeekOffset(my);
    setView('peek');
    state.peekDblClickGuard = { at: performance.now(), x: clientX, y: clientY };
  }

  el.standbyView.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      stopAutoDemo();
      const unread = unreadItems();
      if (unread.length === 1) {
        state.peekItemId = unread[0].id;
        state.peekTempOffset = null;
        state.peekDblClickGuard = null;
        setView('peek');
      } else {
        setView('expanded');
      }
    }
  });

  window.addEventListener('pointermove', (e) => {
    if (state.peekDblClickGuard) {
      isPeekDblClickGuardActive(e.clientX, e.clientY);
    }
    if (!state.pointerDown || e.pointerId !== state.pointerId) return;
    const dist = Math.hypot(e.clientX - state.downClientX, e.clientY - state.downClientY);
    if (!state.dragging && dist >= DRAG_THRESHOLD_PX) {
      state.dragging = true;
      state.phase = 'rail';
      state.peekTempOffset = null;
      state.peekDblClickGuard = null;
      if (state.downSource === 'expanded') {
        state.dragFromExpanded = true;
        state.view = 'standby';
        phys.x = e.clientX;
        phys.y = e.clientY;
        renderAll();
      }
      document.body.classList.add('is-dragging-cursor');
      try { el.shell.setPointerCapture(e.pointerId); } catch (_) {}
    }
    if (state.dragging) {
      processDragTarget(e.clientX, e.clientY);
    }
  });

  window.addEventListener('pointerup', (e) => {
    if (!state.pointerDown || e.pointerId !== state.pointerId) return;
    if (state.dragging) {
      finishDrag(true);
    } else {
      const src = state.downSource;
      state.pointerDown = false;
      state.pointerId = null;
      state.downSource = null;
      document.body.classList.remove('is-dragging-cursor');
      if (src === 'standby') {
        const unread = unreadItems();
        if (unread.length === 1) {
          openSingleUnreadPeek(unread[0], e.clientX, e.clientY);
        } else {
          setView('expanded');
        }
      } else if (src === 'silent') {
        setView('standby');
      }
    }
  });

  window.addEventListener('pointercancel', (e) => {
    if (!state.pointerDown || e.pointerId !== state.pointerId) return;
    if (state.dragging) {
      finishDrag(false);
    } else {
      state.pointerDown = false;
      state.pointerId = null;
      state.downSource = null;
      document.body.classList.remove('is-dragging-cursor');
    }
  });

  window.addEventListener('contextmenu', (e) => {
    if (state.dragging) {
      e.preventDefault();
      finishDrag(false);
    }
  });

  el.silentView.addEventListener('pointerenter', () => {
    if (state.view !== 'silent' || state.dragging) return;
    if (state.dock === 'top' && !state.reducedMotion) {
      state.dwellActive = true;
      state.dwellStartTs = performance.now();
      ensureAnimLoop();
    } else {
      setView('standby');
    }
  });

  el.silentView.addEventListener('pointerleave', () => {
    cancelSilentDwell();
  });

  el.shell.addEventListener('pointerenter', () => {
    state.pointerInsideShell = true;
    clearTimeout(state.silentIdleTimer);
    if (state.view === 'peek') state.peekHoverHold = true;
  });
  el.shell.addEventListener('pointerleave', () => {
    state.pointerInsideShell = false;
    if (state.view === 'peek') {
      state.peekHoverHold = false;
      state.peekLastTs = performance.now();
      ensureAnimLoop();
    }
    scheduleSilentReturnIfIdle();
  });

  // Capture-phase double-click guard inside Peek so rapid in-place second click always jumps
  el.shell.addEventListener('click', (e) => {
    if (isPeekDblClickGuardActive(e.clientX, e.clientY)) {
      e.preventDefault();
      e.stopPropagation();
      stopAutoDemo();
      performPeekJump();
    }
  }, true);

  // Peek interactions
  el.peekCloseBtn.addEventListener('click', (e) => {
    e.stopPropagation();
    stopAutoDemo();
    setView(unreadItems().length > 0 ? 'standby' : 'silent');
  });
  el.peekBody.addEventListener('click', () => {
    stopAutoDemo();
    performPeekJump();
  });
  el.peekReadBtn.addEventListener('click', () => {
    stopAutoDemo();
    const item = state.items.find((i) => i.id === state.peekItemId);
    if (item) item.read = true;
    setView(unreadItems().length > 0 ? 'standby' : 'silent');
  });
  el.peekExpandBtn.addEventListener('click', () => {
    stopAutoDemo();
    setView('expanded');
  });

  // Expanded header & toolbar
  el.expHeader.addEventListener('click', () => {
    if (performance.now() < state.suppressDragClickUntil) return;
    stopAutoDemo();
    setView('standby');
  });
  el.expHeader.addEventListener('keydown', (e) => {
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      setView('standby');
    }
  });
  el.btnAutoJump.addEventListener('click', () => {
    state.autoJump = !state.autoJump;
    renderAll();
  });
  el.btnPeekAutoHide.addEventListener('click', () => {
    state.peekAutoHide = !state.peekAutoHide;
    renderAll();
    ensureAnimLoop();
  });
  el.btnMarkAllRead.addEventListener('click', () => {
    state.items.forEach((i) => { i.read = true; });
    renderAll();
    scheduleSilentReturnIfIdle();
  });
  el.btnClearAll.addEventListener('click', () => {
    const remaining = state.items.filter((i) => !i.read);
    if (remaining.length === state.items.length) {
      if (state.items.length > 0) {
        el.jumpBannerTag.textContent = 'PATS // INFO';
        el.jumpBannerText.textContent = '没有可清空的已读通知（未读已保留）';
        el.jumpBanner.classList.add('show');
        clearTimeout(state.jumpBannerTimer);
        state.jumpBannerTimer = window.setTimeout(() => {
          el.jumpBanner.classList.remove('show');
        }, 2000);
      }
      return;
    }
    state.items = remaining;
    renderAll();
    scheduleSilentReturnIfIdle();
  });

  // Click anywhere outside shell in desktop to collapse Expanded
  WORK.workEl.addEventListener('click', (e) => {
    if (performance.now() < state.suppressDragClickUntil) return;
    if (!el.shell.contains(e.target) && state.view === 'expanded') {
      setView('standby');
    }
  });

  // Control bar buttons
  el.btnSimApproval.addEventListener('click', () => {
    stopAutoDemo();
    injectNotification('approval');
  });
  if (el.btnSimQuestion) {
    el.btnSimQuestion.addEventListener('click', () => {
      stopAutoDemo();
      injectNotification('question');
    });
  }
  el.btnSimFinished.addEventListener('click', () => {
    stopAutoDemo();
    injectNotification('finished');
  });
  document.querySelectorAll('button[data-concept]').forEach((btn) => {
    btn.addEventListener('click', () => {
      stopAutoDemo();
      setConcept(btn.dataset.concept);
    });
  });
  el.btnAutoDemo.addEventListener('click', startAutoDemo);
  el.btnBgToggle.addEventListener('click', () => {
    state.bgMode = state.bgMode === 'light' ? 'dark' : 'light';
    el.stageScaler.dataset.bg = state.bgMode;
    el.btnBgToggle.textContent = state.bgMode === 'light' ? '浅色背景' : '深色背景';
  });
  el.btnReducedMotion.addEventListener('click', () => {
    state.reducedMotion = !state.reducedMotion;
    el.root.dataset.reducedMotion = state.reducedMotion ? 'true' : 'false';
    el.btnReducedMotion.classList.toggle('active', state.reducedMotion);
  });

  // Style cards scroll up & switch style
  document.querySelectorAll('[data-style-card]').forEach((card) => {
    card.addEventListener('click', () => {
      stopAutoDemo();
      setConcept(card.dataset.styleCard);
      const sec = document.getElementById('demo-stage');
      if (sec) sec.scrollIntoView({ behavior: state.reducedMotion ? 'auto' : 'smooth', block: 'start' });
    });
  });

  // Copy build commands button
  el.btnCopyCmds.addEventListener('click', () => {
    const text = el.buildCmds.textContent.trim();
    const markDone = () => {
      const old = el.btnCopyCmds.textContent;
      el.btnCopyCmds.textContent = '已复制 ✓';
      window.setTimeout(() => { el.btnCopyCmds.textContent = old; }, 1600);
    };
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(markDone).catch(markDone);
    } else {
      const ta = document.createElement('textarea');
      ta.value = text;
      document.body.appendChild(ta);
      ta.select();
      try { document.execCommand('copy'); } catch (_) {}
      document.body.removeChild(ta);
      markDone();
    }
  });

  // Keyboard shortcuts
  window.addEventListener('keydown', (e) => {
    if (e.target && (e.target.tagName === 'INPUT' || e.target.tagName === 'TEXTAREA')) return;
    if (e.key === '1') setConcept('morph');
    else if (e.key === '2') setConcept('platen');
    else if (e.key === '3') setConcept('beacon');
    else if (e.key === 'Escape') {
      if (state.dragging) finishDrag(false);
      else if (state.autoDemo) stopAutoDemo();
      else if (state.view === 'expanded') setView('standby');
    }
  });

  // ResizeObserver for crisp responsive scaling
  if (typeof ResizeObserver !== 'undefined') {
    const ro = new ResizeObserver(() => updateStageScale());
    ro.observe(el.stageViewport);
  }
  window.addEventListener('resize', updateStageScale);

  /* =====================================================================
   *  Initialize
   * ===================================================================== */
  el.root.dataset.reducedMotion = state.reducedMotion ? 'true' : 'false';
  el.btnReducedMotion.classList.toggle('active', state.reducedMotion);
  el.stageScaler.dataset.bg = state.bgMode;
  el.btnBgToggle.textContent = state.bgMode === 'light' ? '浅色背景' : '深色背景';
  renderAll();
  updateStageScale();
})();
