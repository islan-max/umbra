// The 3D mouse: loads mouse.glb, lights it, and reports where each button is on screen.
import * as THREE from "three";
import { GLTFLoader } from "three/addons/loaders/GLTFLoader.js";
import { OrbitControls } from "three/addons/controls/OrbitControls.js";
import { RoomEnvironment } from "three/addons/environments/RoomEnvironment.js";

// Same order as the buttons in the settings.
const PARTS = ["button_left", "button_right", "wheel", "button_side_front", "button_side_back", "button_dpi"];
const ACCENT = new THREE.Color(0x0a84ff);
const CENTER = 2.0; // height of the middle of the mouse, in cm
const FINISH = {
  white: { shell: 0xb9bac0, base: 0x17171a, logo: 0x46474e },
  black: { shell: 0x1c1c1f, base: 0x111113, logo: 0x8e8f96 },
};
// [azimuth, angle from the top, distance]
const VIEWS = {
  buttons: [-0.30, 0.52, 46],
  front: [0, 0.34, 46],
  side: [-1.12, 1.02, 44],
  under: [-0.25, 0.42, 44],
  dpi: [-2.45, 1.08, 44],
  perf: [0, 0.08, 46],
  power: [-1.57, 1.36, 44],
  macros: [-0.85, 0.85, 46],
  settings: [0.75, 0.95, 44],
};

function blob(inner, outer) {
  const c = document.createElement("canvas");
  c.width = c.height = 256;
  const g = c.getContext("2d");
  const fill = g.createRadialGradient(128, 128, 0, 128, 128, 128);
  fill.addColorStop(0, inner);
  fill.addColorStop(1, outer);
  g.fillStyle = fill;
  g.fillRect(0, 0, 256, 256);
  const texture = new THREE.CanvasTexture(c);
  texture.colorSpace = THREE.SRGBColorSpace;
  return texture;
}

export async function createScene(container, { onPick, onFrame }) {
  const renderer = new THREE.WebGLRenderer({ antialias: true, alpha: true });
  renderer.setPixelRatio(Math.min(devicePixelRatio, 2));
  renderer.toneMapping = THREE.ACESFilmicToneMapping;
  renderer.toneMappingExposure = 0.88;
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.PCFShadowMap;

  const scene = new THREE.Scene();
  const pmrem = new THREE.PMREMGenerator(renderer);
  scene.environment = pmrem.fromScene(new RoomEnvironment(), 0.04).texture;
  scene.environmentIntensity = 0.42;

  const key = new THREE.DirectionalLight(0xffffff, 1.55);
  key.position.set(-9, 20, 7);
  key.castShadow = true;
  key.shadow.mapSize.set(2048, 2048);
  Object.assign(key.shadow.camera, { left: -14, right: 14, top: 14, bottom: -14 });
  key.shadow.radius = 9;
  key.shadow.bias = -0.0004;
  key.shadow.normalBias = 0.04;
  const rim = new THREE.DirectionalLight(0x9db8ff, 1.3);
  rim.position.set(12, 6, -14);
  scene.add(key, rim);

  const floor = new THREE.Group();
  const flat = (w, h, material, y) => {
    const m = new THREE.Mesh(new THREE.PlaneGeometry(w, h), material);
    m.rotation.x = -Math.PI / 2;
    m.position.y = y;
    floor.add(m);
    return m;
  };
  const soft = map => new THREE.MeshBasicMaterial({ map, transparent: true, depthWrite: false, toneMapped: false });
  flat(34, 34, soft(blob("rgba(150,155,170,.16)", "rgba(150,155,170,0)")), -0.06);
  flat(11, 18, soft(blob("rgba(0,0,0,.85)", "rgba(0,0,0,0)")), -0.04);
  flat(40, 40, new THREE.ShadowMaterial({ opacity: 0.38 }), -0.02).receiveShadow = true;
  scene.add(floor);

  const gltf = await new GLTFLoader().loadAsync("/mouse.glb");
  const model = gltf.scene;
  const pivot = new THREE.Group(); // lets the mouse turn over to show the DPI button
  pivot.position.y = CENTER;
  model.position.y = -CENTER;
  pivot.add(model);
  scene.add(pivot);

  const meshes = [];
  const painted = [];
  model.traverse(o => {
    if (!o.isMesh) return;
    o.material = o.material.clone();
    o.material.side = THREE.DoubleSide;
    o.castShadow = o.receiveShadow = true;
    meshes.push(o);
    if (o.material.name in FINISH.white) painted.push(o);
  });
  const parts = PARTS.map(name => model.getObjectByName(name));
  const anchors = PARTS.map((_, i) => model.getObjectByName("anchor_" + i));
  const colors = new Map();

  const camera = new THREE.PerspectiveCamera(24, 1, 1, 400);
  container.appendChild(renderer.domElement);
  const controls = new OrbitControls(camera, renderer.domElement);
  controls.target.set(0, CENTER - 0.4, 0);
  controls.enablePan = false;
  controls.enableZoom = true;
  controls.enableDamping = true;
  controls.dampingFactor = 0.09;
  controls.rotateSpeed = 0.7;
  controls.maxPolarAngle = 1.5;

  let selected = null, hover = null, tween = null, dirty = true, flip = 0, flipTarget = 0, zoom = 1;
  const here = new THREE.Spherical();

  function place(theta, phi, radius) {
    camera.position.setFromSphericalCoords(radius, phi, theta).add(controls.target);
    camera.lookAt(controls.target);
  }

  function setView(name, instant) {
    const [theta, phi, radius] = VIEWS[name] ?? VIEWS.buttons;
    here.setFromVector3(camera.position.clone().sub(controls.target));
    let turn = theta - here.theta;
    turn -= Math.round(turn / (2 * Math.PI)) * 2 * Math.PI; // shortest way around
    const to = [here.theta + turn, phi, radius * zoom];
    if (instant) { place(...to); dirty = true; return; }
    tween = { from: [here.theta, here.phi, here.radius], to, start: performance.now() };
  }

  function paint() {
    parts.forEach((part, i) => {
      if (!part) return;
      const base = colors.get(part) ?? part.material.color.clone();
      colors.set(part, base);
      const k = i === selected ? 0.75 : i === hover ? 0.3 : 0;
      part.material.color.copy(base).lerp(ACCENT, k);
      part.material.emissive.copy(ACCENT);
      part.material.emissiveIntensity = k * 0.5;
    });
    dirty = true;
  }

  function setFinish(name) {
    const finish = FINISH[name] ?? FINISH.white;
    for (const m of painted) {
      m.material.color.set(finish[m.material.name]);
      colors.delete(m);
    }
    paint();
  }

  const ray = new THREE.Raycaster();
  const pointer = new THREE.Vector2();
  function partAt(event) {
    const box = renderer.domElement.getBoundingClientRect();
    pointer.set(((event.clientX - box.left) / box.width) * 2 - 1, -((event.clientY - box.top) / box.height) * 2 + 1);
    ray.setFromCamera(pointer, camera);
    const hit = ray.intersectObjects(meshes, false)[0];
    const index = hit ? parts.indexOf(hit.object) : -1;
    return index < 0 ? null : index;
  }
  let down = null;
  renderer.domElement.addEventListener("pointerdown", e => { down = [e.clientX, e.clientY]; tween = null; });
  renderer.domElement.addEventListener("pointerup", e => {
    if (down && Math.hypot(e.clientX - down[0], e.clientY - down[1]) < 5) {
      const i = partAt(e);
      if (i !== null) onPick(i);
    }
    down = null;
  });
  renderer.domElement.addEventListener("pointermove", e => {
    if (down) return;
    const i = partAt(e);
    renderer.domElement.style.cursor = i === null ? "grab" : "pointer";
    if (i !== hover) { hover = i; paint(); }
  });

  function resize() {
    const w = container.clientWidth, h = container.clientHeight;
    if (!w || !h) return;
    renderer.setSize(w, h);
    camera.aspect = w / h;
    // Keep the whole mouse and the labels visible in narrow or short windows.
    camera.zoom = Math.min(1, Math.max(0.62, (w / h) * 1.25));
    camera.updateProjectionMatrix();
    dirty = true;
  }
  new ResizeObserver(resize).observe(container);
  resize();

  const point = new THREE.Vector3();
  const direction = new THREE.Vector3();
  /** Screen position of button i, and whether the body is hiding it. */
  function project(i) {
    anchors[i].getWorldPosition(point);
    direction.copy(point).sub(camera.position);
    const distance = direction.length();
    ray.set(camera.position, direction.normalize());
    const hit = ray.intersectObjects(meshes, false)[0];
    const hidden = !!hit && hit.object !== parts[i] && hit.distance < distance - 0.7;
    point.project(camera);
    return {
      x: ((point.x + 1) / 2) * container.clientWidth,
      y: ((1 - point.y) / 2) * container.clientHeight,
      hidden,
    };
  }

  place(VIEWS.buttons[0] - 1.4, 1.15, 58);
  setView("buttons");

  renderer.setAnimationLoop(now => {
    let moving = false;
    if (tween) {
      const t = Math.min(1, (now - tween.start) / 750);
      const e = 1 - (1 - t) ** 3;
      place(...tween.from.map((v, i) => v + (tween.to[i] - v) * e));
      if (t === 1) tween = null;
      moving = true;
    }
    if (Math.abs(flip - flipTarget) > 0.002) {
      flip += (flipTarget - flip) * 0.14;
      moving = true;
    } else if (flip !== flipTarget) {
      flip = flipTarget;
      moving = true;
    }
    pivot.rotation.z = flip * Math.PI;
    pivot.position.y = CENTER + Math.sin(flip * Math.PI) * 2.5;
    const turned = controls.update();
    if (moving || turned || dirty) {
      dirty = false;
      scene.updateMatrixWorld();
      renderer.render(scene, camera);
      onFrame(project);
    }
  });

  return {
    setView,
    setFinish,
    select(i) { selected = i; paint(); },
    hover(i) { hover = i; paint(); },
    turnOver(yes) { flipTarget = yes ? 1 : 0; dirty = true; },
    redraw() { dirty = true; },
  };
}
