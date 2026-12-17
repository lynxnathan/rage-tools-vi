// Interactive 3D viewport for the workbench, rendered from /look.glb with Three.js (MIT,
// vendored under tools/vendor/three). Controls follow Blender: drag (left or middle) orbits,
// Shift+ drag or right-drag pans, wheel / Ctrl+drag zooms, double-click frames the character.
import * as THREE from 'three';
import { GLTFLoader } from '/vendor/three/loaders/GLTFLoader.js';
import { createRayTracer } from '/rtviewer.js?v=20261217a';

export function createViewer(canvas, opts = {}) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: true, alpha: true, preserveDrawingBuffer: true });
  renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
  renderer.outputColorSpace = THREE.SRGBColorSpace;
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 1.02;
  renderer.setClearColor(0x000000, 0);

  const scene = new THREE.Scene();
  const camera = new THREE.PerspectiveCamera(35, 1, 0.01, 1000);
  camera.up.set(0, 1, 0);

  const hemi = new THREE.HemisphereLight(0xffffff, 0x353846, 1.9);
  scene.add(hemi);
  const key = new THREE.DirectionalLight(0xffffff, 2.2);
  key.position.set(2.5, 4.0, 3.0);
  scene.add(key);
  const fill = new THREE.DirectionalLight(0x9fb0ff, 0.75);
  fill.position.set(-3.0, 1.2, 2.0);
  scene.add(fill);
  const rim = new THREE.DirectionalLight(0xffd5c8, 0.65);
  rim.position.set(0.5, 2.0, -4.0);
  scene.add(rim);

  const emit = (event, detail) => { if (opts.onStage) opts.onStage(event, detail); };
  const loader = new GLTFLoader();
  let model = null;
  let modelToken = 0;
  let loaded = false;
  let needsRender = true;
  let animModel = null, animMixer = null, animClips = [], animAction = null, animIndex = 0;
  let animActive = false, animPlaying = false, animHair = null, animSourceUrl = '';
  const animByteCache = new Map();   // fetched clip GLBs (URL-keyed LRU; HTTP cache also immutable)
  const ANIM_BYTE_CACHE_MAX = 6;
  const rtCanvas = opts.rtCanvas || null;
  const rt = rtCanvas ? createRayTracer(rtCanvas, { onStage: (event, detail) => emit('rt:' + event, detail) }) : null;
  let rtReady = false;
  let rtFailed = rt === null;
  let lastRtSamples = -1;
  let renderMode = 'ray';
  const rtOpts = { bounces: 1, spp: 1, shadows: true, render_scale: 0.67, upscaler: 'fsr' };
  if (rtCanvas) { rtCanvas.style.opacity = '0'; }

  // View in glTF Y-up spherical coordinates around target: camera at
  // target + radius * (sin(phi) sin(theta), cos(phi), sin(phi) cos(theta)).
  const cur = { target: new THREE.Vector3(0, 1, 0), theta: Math.PI / 2 - 0.6, phi: Math.PI / 2 - 0.22, radius: 3.0 };
  let home = { target: cur.target.clone(), theta: cur.theta, phi: cur.phi, radius: cur.radius };
  let minRadius = 0.2;
  let maxRadius = 40;

  function zoomPercent() {
    return Math.max(1, Math.round(home.radius / Math.max(cur.radius, 1e-4) * 100));
  }
  function notifyZoom() {
    if (opts.onZoom) opts.onZoom(zoomPercent());
  }
  function applyCamera() {
    const sp = Math.sin(cur.phi);
    camera.position.set(
      cur.target.x + cur.radius * sp * Math.sin(cur.theta),
      cur.target.y + cur.radius * Math.cos(cur.phi),
      cur.target.z + cur.radius * sp * Math.cos(cur.theta),
    );
    camera.lookAt(cur.target);
    camera.near = Math.max(0.005, cur.radius * 0.004);
    camera.far = Math.max(1000, cur.radius * 100);
    camera.updateProjectionMatrix();
    camera.updateMatrixWorld();
  }
  function mark() { needsRender = true; }

  function computeHome() {
    if (!model) return;
    const box = new THREE.Box3().setFromObject(model);
    if (box.isEmpty()) return;
    const center = box.getCenter(new THREE.Vector3());
    const size = box.getSize(new THREE.Vector3());
    const diagonal = size.length();
    const fov = THREE.MathUtils.degToRad(camera.fov);
    const radius = Math.max(diagonal * 0.5 / Math.tan(fov * 0.5), 0.35) * 1.12;
    home = {
      target: center,
      theta: Math.PI / 2 - 0.6,
      phi: Math.PI / 2 - 0.22,
      radius,
    };
    minRadius = Math.max(0.08, radius * 0.12);
    maxRadius = Math.max(12, radius * 8);
  }

  function setHome(reset = true) {
    if (!model) return;
    if (reset) {
      cur.target.copy(home.target);
      cur.theta = home.theta;
      cur.phi = home.phi;
      cur.radius = home.radius;
      notifyZoom();
      mark();
    }
  }

  function resetView() { setHome(true); }

  function zoomBy(factor) {
    cur.radius = THREE.MathUtils.clamp(cur.radius * factor, minRadius, maxRadius);
    notifyZoom();
    mark();
  }

  function panBy(dx, dy) {
    const height = Math.max(1, canvas.clientHeight);
    const scale = 2.0 * cur.radius * Math.tan(THREE.MathUtils.degToRad(camera.fov) * 0.5) / height;
    const right = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 0);
    const up = new THREE.Vector3().setFromMatrixColumn(camera.matrixWorld, 1);
    cur.target.addScaledVector(right, -dx * scale);
    cur.target.addScaledVector(up, dy * scale);
    mark();
  }

  function orbitBy(dx, dy) {
    cur.theta -= dx * 0.006;
    cur.phi = THREE.MathUtils.clamp(cur.phi - dy * 0.006, 0.05, Math.PI - 0.05);
    mark();
  }

  function dollyBy(dy) {
    cur.radius = THREE.MathUtils.clamp(cur.radius * Math.exp(dy * 0.012), minRadius, maxRadius);
    notifyZoom();
    mark();
  }

  // Pointer handling: left or middle drag orbits; Shift+any drag, or right-drag, pans;
  // Ctrl+any drag (or Ctrl+middle) zooms; wheel zooms. Blender-like and forgiving of button maps.
  const buttons = new Map();
  const touches = new Map();
  let mode = null;
  let last = null;
  let pinch = null;

  function setCursor(modeName) {
    canvas.style.cursor = modeName ? (modeName === 'orbit' ? 'grabbing' : 'move') : 'grab';
  }

  canvas.addEventListener('contextmenu', (e) => e.preventDefault());
  canvas.addEventListener('pointerdown', (e) => {
    if (e.pointerType === 'touch') {
      touches.set(e.pointerId, { x: e.clientX, y: e.clientY });
      canvas.setPointerCapture(e.pointerId);
      if (touches.size === 1) { mode = 'orbit'; last = { x: e.clientX, y: e.clientY, id: e.pointerId }; }
      else if (touches.size === 2) { mode = 'pinch'; pinch = null; }
      setCursor(mode === 'orbit' ? 'orbit' : 'pan');
      e.preventDefault();
      return;
    }
    if (e.button !== 0 && e.button !== 1 && e.button !== 2) return;
    let m = 'orbit';
    if (e.ctrlKey || e.metaKey) m = 'dolly';
    else if (e.shiftKey || e.button === 2) m = 'pan';
    buttons.set(e.pointerId, { mode: m, x: e.clientX, y: e.clientY });
    mode = m;
    last = { x: e.clientX, y: e.clientY, id: e.pointerId };
    try { canvas.setPointerCapture(e.pointerId); } catch (_) {}
    setCursor(m);
    e.preventDefault();
  });

  canvas.addEventListener('pointermove', (e) => {
    if (e.pointerType === 'touch' && touches.has(e.pointerId)) {
      touches.set(e.pointerId, { x: e.clientX, y: e.clientY });
      if (touches.size === 1 && mode === 'orbit' && last && last.id === e.pointerId) {
        const dx = e.clientX - last.x, dy = e.clientY - last.y;
        last = { x: e.clientX, y: e.clientY, id: e.pointerId };
        orbitBy(dx, dy);
      } else if (touches.size === 2) {
        const pts = [...touches.values()];
        const cx = (pts[0].x + pts[1].x) * 0.5;
        const cy = (pts[0].y + pts[1].y) * 0.5;
        const dist = Math.hypot(pts[0].x - pts[1].x, pts[0].y - pts[1].y) || 1;
        if (pinch) {
          panBy(cx - pinch.cx, cy - pinch.cy);
          cur.radius = THREE.MathUtils.clamp(cur.radius * (pinch.dist / dist), minRadius, maxRadius);
          notifyZoom();
          mark();
        }
        pinch = { cx, cy, dist };
      }
      e.preventDefault();
      return;
    }
    const state = buttons.get(e.pointerId);
    if (!state) return;
    const dx = e.clientX - state.x, dy = e.clientY - state.y;
    state.x = e.clientX; state.y = e.clientY;
    if (state.mode === 'pan') panBy(dx, dy);
    else if (state.mode === 'dolly') dollyBy(dy);
    else orbitBy(dx, dy);
    e.preventDefault();
  });

  function endPointer(e) {
    if (e.pointerType === 'touch') {
      touches.delete(e.pointerId);
      if (touches.size === 1) {
        const [id, p] = [...touches.entries()][0];
        mode = 'orbit'; last = { x: p.x, y: p.y, id };
      } else if (touches.size === 0) {
        mode = null; last = null; pinch = null;
      }
      try { canvas.releasePointerCapture(e.pointerId); } catch (_) {}
      setCursor(mode === 'orbit' ? 'orbit' : null);
      return;
    }
    buttons.delete(e.pointerId);
    if (buttons.size === 0) { mode = null; last = null; setCursor(null); }
    try { canvas.releasePointerCapture(e.pointerId); } catch (_) {}
  }
  canvas.addEventListener('pointerup', endPointer);
  canvas.addEventListener('pointercancel', endPointer);
  canvas.addEventListener('wheel', (e) => {
    e.preventDefault();
    const delta = THREE.MathUtils.clamp(e.deltaY, -240, 240);
    zoomBy(Math.exp(delta * 0.0014));
  }, { passive: false });
  canvas.addEventListener('dblclick', (e) => { e.preventDefault(); resetView(); });

  function resize() {
    const width = Math.max(1, canvas.clientWidth || (canvas.parentElement && canvas.parentElement.clientWidth) || 1);
    const height = Math.max(1, canvas.clientHeight || (canvas.parentElement && canvas.parentElement.clientHeight) || 1);
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    renderer.setPixelRatio(dpr);
    renderer.setSize(width, height, false);
    camera.aspect = width / height;
    camera.updateProjectionMatrix();
    mark();
  }
  const ro = new ResizeObserver(resize);
  ro.observe(canvas);
  window.addEventListener('resize', resize);

  function disposeModel(obj) {
    if (!obj) return;
    const seen = new Set();
    obj.traverse((o) => {
      if (o.geometry) o.geometry.dispose();
      if (o.material) {
        const mats = Array.isArray(o.material) ? o.material : [o.material];
        for (const m of mats) {
          if (seen.has(m)) continue;
          seen.add(m);
          for (const key of ['map', 'normalMap', 'roughnessMap', 'metalnessMap', 'emissiveMap', 'alphaMap', 'aoMap']) {
            if (m[key] && m[key].dispose) m[key].dispose();
          }
          if (m.dispose) m.dispose();
        }
      }
    });
  }

  function animationState() {
    return { ready: !!animModel, active: animActive, playing: animPlaying, index: animIndex,
             clip: animClips[animIndex] ? animClips[animIndex].name : '',
             time: animAction ? animAction.time : 0,
             duration: animAction ? animAction.getClip().duration : 0,
             url: animSourceUrl, hair: !!animHair,
             staticVisible: model ? !!model.visible : null,
             animVisible: animModel ? !!animModel.visible : null };
  }
  function emitAnimation() { if (opts.onAnimation) opts.onAnimation(animationState()); }

  function hairMaterial(m) {
    // Static hair is labelled `hair`; animation GLBs name hair drawables `hairlob_...`.
    const name = (m && m.name) || '';
    if (!/hair/i.test(name) || /under/i.test(name)) return m;
    if (!THREE.MeshPhysicalMaterial) return m;
    const pm = new THREE.MeshPhysicalMaterial({
      map: m.map || null,
      color: m.color ? m.color.clone() : new THREE.Color(1, 1, 1),
      roughness: 0.58, metalness: 0.0, side: THREE.DoubleSide,
      sheen: 1.0, sheenRoughness: 0.45, sheenColor: new THREE.Color(0.55, 0.42, 0.30),
    });
    pm.name = m.name;   // keep `hair` so findStaticHair() can clone it onto the animated head
    if (pm.map) {
      pm.map.colorSpace = THREE.SRGBColorSpace;
      // Hair's swatch is a 16-column variant ramp; keep it un-mipmapped (mips blend
      // hair with the dark brows/lashes columns into speckles).
      pm.map.generateMipmaps = false;
      pm.map.minFilter = THREE.LinearFilter;
      pm.map.magFilter = THREE.LinearFilter;
      pm.map.wrapS = THREE.ClampToEdgeWrapping;
      pm.map.wrapT = THREE.ClampToEdgeWrapping;
      pm.map.needsUpdate = true;
    }
    return pm;
  }
  function prepareMaterials(root) {
    root.traverse((o) => {
      if (!o.isMesh) return;
      o.frustumCulled = false;
      const wasArray = Array.isArray(o.material);
      const mats = wasArray ? o.material : [o.material];
      const next = mats.map((m) => {
        if (!m) return m;
        const hm = hairMaterial(m);
        if (hm !== m) return hm;
        return m;
      });
      if (wasArray) o.material = next;
      else if (next[0] !== o.material) o.material = next[0];
      for (const m of next) {
        if (!m) continue;
        m.side = THREE.DoubleSide;
        if (m.map) { m.map.colorSpace = THREE.SRGBColorSpace; m.map.needsUpdate = true; }
        if (m.normalMap) { m.normalScale = new THREE.Vector2(1, 1); }
        if ('metalness' in m) m.metalness = 0;
        if ('roughness' in m) m.roughness = /hair/i.test(m.name || '') ? 0.58 : 0.95;
        m.needsUpdate = true;
      }
    });
  }

  function resetAnimation() {
    if (animHair) { scene.remove(animHair); animHair = null; }
    if (animModel) { scene.remove(animModel); disposeModel(animModel); }
    animModel = null; animMixer = null; animClips = []; animAction = null; animIndex = 0;
    animActive = false; animPlaying = false; animSourceUrl = '';
    if (model) model.visible = true;
    updateCanvasVisibility();
    emitAnimation();
  }

  function findStaticHair() {
    let found = null;
    if (!model) return null;
    model.traverse((o) => {
      if (found || !o.isMesh) return;
      const mats = Array.isArray(o.material) ? o.material : [o.material];
      if (mats.some((m) => m && /^hair$/i.test(m.name || ''))) found = o;
    });
    return found;
  }

  function attachStaticHair(animRoot) {
    const hairMesh = findStaticHair();
    if (!hairMesh) return null;
    const headBone = animRoot.getObjectByName('SKEL_Head');
    if (!headBone) return null;
    scene.updateMatrixWorld(true);
    const hair = hairMesh.clone(true);
    hair.frustumCulled = false;
    hair.matrixAutoUpdate = false;
    hair.matrix.copy(hairMesh.matrixWorld);
    hair.matrix.decompose(hair.position, hair.quaternion, hair.scale);
    hair.matrixAutoUpdate = true;
    scene.add(hair);
    scene.updateMatrixWorld(true);
    headBone.attach(hair);
    return hair;
  }

  async function fetchAnimationBytes(url) {
    if (animByteCache.has(url)) {
      const hit = animByteCache.get(url);
      animByteCache.delete(url); animByteCache.set(url, hit);
      return hit;
    }
    const response = await fetch(url, { cache: 'force-cache' });
    if (!response.ok) throw new Error('look-anim.glb HTTP ' + response.status);
    const buffer = await response.arrayBuffer();
    animByteCache.set(url, buffer);
    while (animByteCache.size > ANIM_BYTE_CACHE_MAX) {
      const oldest = animByteCache.keys().next().value;
      animByteCache.delete(oldest);
    }
    return buffer;
  }

  async function loadAnimation(url) {
    const buffer = await fetchAnimationBytes(url);
    const gltf = await new Promise((resolve, reject) => loader.parse(buffer, '', resolve, reject));
    const next = gltf.scene;
    prepareMaterials(next);
    const clips = gltf.animations || [];
    if (!clips.length) throw new Error('animation GLB has no clips');
    if (animHair) { scene.remove(animHair); animHair = null; }
    if (animModel) { scene.remove(animModel); disposeModel(animModel); }
    if (animMixer) animMixer.stopAllAction();
    scene.add(next);
    next.visible = false;
    scene.updateMatrixWorld(true);
    animModel = next;
    animMixer = new THREE.AnimationMixer(next);
    animClips = clips;
    animIndex = 0; animAction = null; animActive = false; animPlaying = false; animSourceUrl = url;
    animHair = attachStaticHair(next);
    emitAnimation();
    return { clips: clips.map((c, i) => ({ index: i, name: c.name, duration: c.duration })) };
  }

  function selectAnimation(index) {
    if (!animModel || !animMixer || !animClips.length) return;
    animIndex = ((Number(index) || 0) % animClips.length + animClips.length) % animClips.length;
    animMixer.stopAllAction();
    animAction = animMixer.clipAction(animClips[animIndex]);
    animAction.reset();
    animAction.setLoop(THREE.LoopRepeat, Infinity);
    animAction.clampWhenFinished = false;
    animAction.play();
    animAction.paused = !animPlaying;
  }

  function setAnimationIndex(index) {
    if (!animModel) return;
    selectAnimation(index);
    if (animActive) {
      if (model) model.visible = false;
      animModel.visible = true;
      if (animAction) animAction.paused = !animPlaying;
    }
    mark();
    emitAnimation();
  }

  function playAnimation() {
    if (!animModel) return;
    if (!animAction) selectAnimation(animIndex);
    if (!animActive) {
      animActive = true;
      if (model) model.visible = false;
      animModel.visible = true;
      updateCanvasVisibility();
    }
    animPlaying = true;
    if (animAction) animAction.paused = false;
    mark();
    emitAnimation();
  }

  function pauseAnimation() {
    if (!animModel) return;
    animPlaying = false;
    if (animAction) animAction.paused = true;
    emitAnimation();
  }

  function leaveAnimation() {
    animActive = false;
    animPlaying = false;
    if (animAction) animAction.paused = true;
    if (animModel) animModel.visible = false;
    if (model) model.visible = true;
    updateCanvasVisibility();
    mark();
    emitAnimation();
  }

  function setAnimationTime(seconds) {
    if (!animAction) return;
    const d = animAction.getClip().duration || 0;
    animPlaying = false;
    animAction.paused = true;
    animAction.time = Math.max(0, Math.min(d, Number(seconds) || 0));
    if (animMixer) animMixer.update(0);
    mark();
    emitAnimation();
  }

  async function load(url) {
    const my = ++modelToken;
    lastRtSamples = -1;
    if (animModel) resetAnimation();
    emit('glb:start', { url });
    let response;
    try { response = await fetch(url); } catch (err) { emit('model:failed', { message: String(err.message || err) }); throw err; }
    if (!response.ok) {
      const err = new Error('look.glb HTTP ' + response.status);
      emit('model:failed', { message: err.message });
      throw err;
    }
    const buffer = await response.arrayBuffer();
    emit('glb:downloaded', { bytes: buffer.byteLength });
    let rtPromise = null;
    if (rt && !rtFailed) {
      rt.setSettings({
        bounces: rtOpts.bounces, spp: rtOpts.spp, shadows: rtOpts.shadows,
        scale: rtOpts.render_scale, upscaler: rtOpts.upscaler,
      });
      rtPromise = rt.setScene(buffer).then(() => {
        if (my !== modelToken) return;
        rtReady = true;
        updateCanvasVisibility();
        mark();
      }).catch(err => {
        console.error('ray tracer scene failed', err);
        rtFailed = true;
        rtReady = false;
        emit('rt:failed', { message: String(err.message || err) });
        updateCanvasVisibility();
        mark();
      });
    }
    const gltf = await new Promise((resolve, reject) => loader.parse(buffer, '', resolve, reject));
    if (my !== modelToken) { disposeModel(gltf.scene); return false; }
    const next = gltf.scene;
    prepareMaterials(next);
    const wasLoaded = loaded;
    if (model) { scene.remove(model); disposeModel(model); }
    model = next;
    scene.add(model);
    computeHome();
    if (!wasLoaded) { setHome(true); loaded = true; }
    else {
      // Keep the user's orbit while a re-rendered look swaps in; only the reset button changes it.
      notifyZoom();
    }
    updateCanvasVisibility();
    resize();
    mark();
    emit('model:ready', {});
    if (rtPromise) rtPromise.catch(() => {});
    return true;
  }

  function renderRayFrame() {
    applyCamera();
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const outW = Math.max(2, Math.round((canvas.clientWidth || canvas.parentElement?.clientWidth || 512) * dpr));
    const outH = Math.max(2, Math.round((canvas.clientHeight || canvas.parentElement?.clientHeight || 512) * dpr));
    rt.render(rtCamera(), outW, outH);
    const samples = rt.samples ? rt.samples() : 0;
    if (samples !== lastRtSamples) {
      lastRtSamples = samples;
      emit('rt:samples', { samples, max: rt.maxSamples, needsMore: rt.needsMore ? rt.needsMore() : false });
    }
  }

  function exportPNG() {
    const animMode = animActive && !!animModel;
    const useRay = !animMode && renderMode === 'ray' && rt && rtReady && !rtFailed;
    let source = canvas;
    if (useRay) {
      renderRayFrame();
      source = rtCanvas;
    } else if (model) {
      applyCamera();
      renderer.render(scene, camera);
    }
    const w = source.width, h = source.height;
    const out = document.createElement('canvas');
    out.width = w; out.height = h;
    const ctx = out.getContext('2d');
    ctx.fillStyle = '#0d0f13';
    ctx.fillRect(0, 0, w, h);
    ctx.drawImage(source, 0, 0);
    return out.toDataURL('image/png');
  }

  function state() {
    return { loaded, theta: cur.theta, phi: cur.phi, radius: cur.radius,
             target: [cur.target.x, cur.target.y, cur.target.z], zoom: zoomPercent(),
             mode: renderMode, rtReady, rtFailed, rtSamples: rt ? rt.samples() : 0,
             rtMaxSamples: rt ? rt.maxSamples : 0, rtCanAccumulate: rt ? !!rt.canAccumulate : false,
             rt: { ...rtOpts } };
  }

  function rtCamera() {
    const sp = Math.sin(cur.phi), cp = Math.cos(cur.phi);
    const st = Math.sin(cur.theta), ct = Math.cos(cur.theta);
    const eye = [
      cur.target.x + cur.radius * sp * st,
      cur.target.y + cur.radius * cp,
      cur.target.z + cur.radius * sp * ct,
    ];
    const target = [cur.target.x, cur.target.y, cur.target.z];
    let fwd = [target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]];
    const fl = Math.hypot(fwd[0], fwd[1], fwd[2]) || 1;
    fwd = [fwd[0] / fl, fwd[1] / fl, fwd[2] / fl];
    const upWorld = [0, 1, 0];
    let right = [
      fwd[1] * upWorld[2] - fwd[2] * upWorld[1],
      fwd[2] * upWorld[0] - fwd[0] * upWorld[2],
      fwd[0] * upWorld[1] - fwd[1] * upWorld[0],
    ];
    const rl = Math.hypot(right[0], right[1], right[2]) || 1;
    right = [right[0] / rl, right[1] / rl, right[2] / rl];
    const up = [
      right[1] * fwd[2] - right[2] * fwd[1],
      right[2] * fwd[0] - right[0] * fwd[2],
      right[0] * fwd[1] - right[1] * fwd[0],
    ];
    return { eye, fwd, right, up, fov: THREE.MathUtils.degToRad(camera.fov) };
  }

  function updateCanvasVisibility() {
    const animMode = animActive && !!animModel;
    const raymode = !animMode && renderMode === 'ray' && rt && rtReady && !rtFailed;
    canvas.style.opacity = raymode ? '0' : '1';
    if (rtCanvas) rtCanvas.style.opacity = raymode ? '1' : '0';
    if (opts.onMode) opts.onMode(raymode ? 'ray' : 'raster');
  }

  function setMode(next) {
    renderMode = next === 'raster' ? 'raster' : 'ray';
    updateCanvasVisibility();
    mark();
  }

  function setHairParams(p) {
    if (p && rt && rt.setHairParams) rt.setHairParams(p);
    mark();
  }

  function setRaySettings(s) {
    if (!s) return;
    if (s.bounces !== undefined) rtOpts.bounces = Math.max(0, Math.min(16, Math.round(Number(s.bounces))));
    if (s.spp !== undefined) rtOpts.spp = Math.max(1, Math.min(2, Number(s.spp)));
    if (s.shadows !== undefined) rtOpts.shadows = !!s.shadows;
    if (s.render_scale !== undefined) rtOpts.render_scale = Math.max(0.25, Math.min(1, Number(s.render_scale)));
    else if (s.scale !== undefined) rtOpts.render_scale = Math.max(0.25, Math.min(1, Number(s.scale)));
    if (s.upscaler !== undefined) rtOpts.upscaler = s.upscaler === 'linear' ? 'linear' : 'fsr';
    if (rt) rt.setSettings({
      bounces: rtOpts.bounces, spp: rtOpts.spp, shadows: rtOpts.shadows,
      scale: rtOpts.render_scale, upscaler: rtOpts.upscaler,
    });
    mark();
  }

  let lastFrameTime = null;
  function frame(now) {
    const dt = lastFrameTime === null ? 0 : Math.min(0.12, Math.max(0, ((now || 0) - lastFrameTime) / 1000));
    if (animActive && animModel) {
      applyCamera();
      if (animPlaying && animMixer) animMixer.update(dt);
      renderer.render(scene, camera);
      needsRender = false;
      emitAnimation();
      lastFrameTime = now;
      requestAnimationFrame(frame);
      return;
    }
    lastFrameTime = now;
    if (needsRender) {
      applyCamera();
      const useRay = renderMode === 'ray' && rt && rtReady && !rtFailed;
      if (useRay) {
        try {
          renderRayFrame();
        } catch (e) {
          console.error('ray tracer render failed', e);
          rtFailed = true;
          emit('rt:failed', { message: String(e.message || e) });
          updateCanvasVisibility();
          needsRender = true;
        }
      } else {
        renderer.render(scene, camera);
      }
      needsRender = false;
    } else if (renderMode === 'ray' && rt && rtReady && !rtFailed && rt.needsMore()) {
      // Progressive accumulation while the camera is still (noise and fine hair alias converge).
      try {
        renderRayFrame();
      } catch (e) {
        console.error('ray tracer accumulation failed', e);
        rtFailed = true;
        updateCanvasVisibility();
      }
    }
    requestAnimationFrame(frame);
  }
  resize();
  setCursor(null);
  requestAnimationFrame(frame);

  return { load, resetView, zoomBy, exportPNG, state, resize, setMode, setRaySettings, setHairParams,
           loadAnimation, setAnimationIndex, playAnimation, pauseAnimation, leaveAnimation,
           setAnimationTime, animationState };
}
