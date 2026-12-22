// High-frequency 120 Hz multi-touch trackpad gesture engine.
// Coalesces pointermove events inside requestAnimationFrame so frames travel
// cleanly at display refresh rate (60 / 90 / 120 Hz) over 9-byte binary frames.

export function attachTrackpadSurface(surfaceEl, opts) {
  const {
    getPrefs,
    onMove,
    onScroll,
    onButton,
    onSpace,
    onHaptic,
    onDragStateChange,
  } = opts;

  const pointers = new Map(); // pointerId -> { x, y, startX, startY, t, lastX, lastY, haloEl }
  let maxPointers = 0;
  let movedDist = 0;
  let gestureStartTime = 0;
  let lastTapTime = 0;
  let lastTapPos = { x: 0, y: 0 };
  let isHoldingDrag = false;
  let dragLockActive = false;

  // Coalesced RAF buffers
  let pendingDx = 0;
  let pendingDy = 0;
  let pendingScrollDx = 0;
  let pendingScrollDy = 0;
  let rafId = null;

  // Three-finger swipe state
  let threeStartCenter = null;
  let threeFired = false;

  // Touch visual halos
  function createHalo(x, y, secondary = false) {
    const el = document.createElement("div");
    el.className = secondary ? "touch-halo secondary" : "touch-halo";
    el.style.transform = `translate3d(${x}px, ${y}px, 0)`;
    surfaceEl.appendChild(el);
    return el;
  }

  function moveHalo(el, x, y) {
    if (!el) return;
    el.style.transform = `translate3d(${x}px, ${y}px, 0)`;
  }

  function removeHalo(el) {
    if (!el) return;
    el.classList.add("fade");
    setTimeout(() => el.remove(), 180);
  }

  function flushFrame() {
    rafId = null;
    if (pendingDx !== 0 || pendingDy !== 0) {
      const dx = pendingDx;
      const dy = pendingDy;
      pendingDx = 0;
      pendingDy = 0;
      onMove(dx, dy);
    }
    if (pendingScrollDx !== 0 || pendingScrollDy !== 0) {
      const sdx = pendingScrollDx;
      const sdy = pendingScrollDy;
      pendingScrollDx = 0;
      pendingScrollDy = 0;
      onScroll(sdx, sdy);
    }
  }

  function scheduleFlush() {
    if (rafId === null) {
      rafId = requestAnimationFrame(flushFrame);
    }
  }

  function accelDelta(rawDx, rawDy, dtMs) {
    const prefs = getPrefs();
    const speed = prefs.pointer_speed ?? 1.35;
    if (!prefs.pointer_accel) {
      return [rawDx * speed, rawDy * speed];
    }
    const dist = Math.hypot(rawDx, rawDy);
    const dt = Math.max(dtMs, 4);
    const velocity = dist / dt; // px / ms
    const gain = 0.72 + Math.min(velocity * 1.45, 2.8);
    return [rawDx * speed * gain, rawDy * speed * gain];
  }

  function localPoint(e) {
    const rect = surfaceEl.getBoundingClientRect();
    return { x: e.clientX - rect.left, y: e.clientY - rect.top };
  }

  function averageCenter() {
    let sx = 0;
    let sy = 0;
    for (const p of pointers.values()) {
      sx += p.x;
      sy += p.y;
    }
    const n = pointers.size || 1;
    return { x: sx / n, y: sy / n };
  }

  function handlePointerDown(e) {
    // Allow internal buttons inside the trackpad overlay to behave normally
    if (e.target.closest("[data-tp-ignore]")) return;
    e.preventDefault();
    try {
      surfaceEl.setPointerCapture(e.pointerId);
    } catch {}

    const pt = localPoint(e);
    const now = performance.now();
    const isFirst = pointers.size === 0;

    if (isFirst) {
      maxPointers = 1;
      movedDist = 0;
      gestureStartTime = now;
      threeFired = false;
      threeStartCenter = null;

      // Double-tap-and-hold drag (classic Mac trackpad gesture!)
      const prefs = getPrefs();
      const sinceTap = now - lastTapTime;
      const distFromTap = Math.hypot(pt.x - lastTapPos.x, pt.y - lastTapPos.y);
      if (sinceTap > 20 && sinceTap < 280 && distFromTap < 28 && !dragLockActive && prefs.tap_to_click) {
        isHoldingDrag = true;
        surfaceEl.classList.add("dragging");
        onDragStateChange?.(true);
        onHaptic?.(10);
        onButton("left", "down");
      }
    } else {
      maxPointers = Math.max(maxPointers, pointers.size + 1);
      if (isHoldingDrag) {
        isHoldingDrag = false;
        surfaceEl.classList.remove("dragging");
        onDragStateChange?.(false);
        onButton("left", "up");
      }
    }

    const halo = createHalo(pt.x, pt.y, pointers.size > 0);
    pointers.set(e.pointerId, {
      x: pt.x,
      y: pt.y,
      lastX: pt.x,
      lastY: pt.y,
      startX: pt.x,
      startY: pt.y,
      t: now,
      haloEl: halo,
    });

    if (pointers.size === 3) {
      threeStartCenter = averageCenter();
      threeFired = false;
    }
  }

  function handlePointerMove(e) {
    const p = pointers.get(e.pointerId);
    if (!p) return;
    e.preventDefault();

    const coalesced = typeof e.getCoalescedEvents === "function" ? e.getCoalescedEvents() : [e];
    const events = coalesced.length > 0 ? coalesced : [e];
    const rect = surfaceEl.getBoundingClientRect();
    const prefs = getPrefs();

    for (const ev of events) {
      const nx = ev.clientX - rect.left;
      const ny = ev.clientY - rect.top;
      const dx = nx - p.lastX;
      const dy = ny - p.lastY;
      const now = performance.now();
      const dt = now - p.t;

      p.lastX = nx;
      p.lastY = ny;
      p.x = nx;
      p.y = ny;
      p.t = now;
      movedDist += Math.hypot(dx, dy);
      moveHalo(p.haloEl, nx, ny);

      if (pointers.size === 1) {
        const [adx, ady] = accelDelta(dx, dy, dt);
        pendingDx += adx;
        pendingDy += ady;
        scheduleFlush();
      } else if (pointers.size === 2) {
        const inv = prefs.natural_scroll ? 1 : -1;
        const scrollMult = (prefs.scroll_speed ?? 1.25) * 1.4;
        // Average both fingers so scrolling feels rock-steady
        pendingScrollDx += (dx / 2) * scrollMult * inv;
        pendingScrollDy += (dy / 2) * scrollMult * inv;
        scheduleFlush();
      } else if (pointers.size >= 3 && threeStartCenter && !threeFired) {
        const center = averageCenter();
        const sdx = center.x - threeStartCenter.x;
        const sdy = center.y - threeStartCenter.y;
        if (Math.hypot(sdx, sdy) > 54) {
          threeFired = true;
          onHaptic?.(14);
          if (Math.abs(sdx) > Math.abs(sdy)) {
            onSpace?.(sdx > 0 ? "prev" : "next");
          } else {
            onSpace?.(sdy < 0 ? "mission_control" : "app_expose");
          }
        }
      }
    }
  }

  function handlePointerUp(e) {
    const p = pointers.get(e.pointerId);
    if (!p) return;
    removeHalo(p.haloEl);
    pointers.delete(e.pointerId);

    if (pointers.size > 0) return;

    // Flush any remaining motion before click/release
    if (rafId !== null) {
      cancelAnimationFrame(rafId);
      flushFrame();
    }

    const isCancel = e.type === "pointercancel";
    const now = performance.now();
    const duration = now - gestureStartTime;
    const prefs = getPrefs();

    if (isHoldingDrag) {
      if (isCancel || !prefs.drag_lock) {
        isHoldingDrag = false;
        dragLockActive = false;
        surfaceEl.classList.remove("dragging");
        onDragStateChange?.(false);
        onButton("left", "up");
        return;
      }
      dragLockActive = true;
      return;
    }

    if (isCancel) {
      maxPointers = 0;
      threeStartCenter = null;
      threeFired = false;
      return;
    }

    if (dragLockActive && movedDist < 12 && duration < 230) {
      dragLockActive = false;
      surfaceEl.classList.remove("dragging");
      onDragStateChange?.(false);
      onButton("left", "up");
      onHaptic?.(8);
      return;
    }

    if (maxPointers === 1 && movedDist < 10 && duration < 220 && prefs.tap_to_click) {
      lastTapTime = now;
      lastTapPos = { x: p.startX, y: p.startY };
      surfaceEl.classList.add("pulse");
      setTimeout(() => surfaceEl.classList.remove("pulse"), 140);
      onHaptic?.(7);
      onButton("left", "click");
    } else if (maxPointers === 2 && movedDist < 18 && duration < 260 && prefs.two_finger_right_click) {
      onHaptic?.(10);
      onButton("right", "click");
    }

    maxPointers = 0;
    threeStartCenter = null;
    threeFired = false;
  }

  surfaceEl.addEventListener("pointerdown", handlePointerDown, { passive: false });
  surfaceEl.addEventListener("pointermove", handlePointerMove, { passive: false });
  surfaceEl.addEventListener("pointerup", handlePointerUp);
  surfaceEl.addEventListener("pointercancel", handlePointerUp);

  return {
    setDragLock(active) {
      dragLockActive = active;
      isHoldingDrag = active;
      surfaceEl.classList.toggle("dragging", active);
      onDragStateChange?.(active);
    },
    destroy() {
      if (rafId !== null) cancelAnimationFrame(rafId);
      surfaceEl.removeEventListener("pointerdown", handlePointerDown);
      surfaceEl.removeEventListener("pointermove", handlePointerMove);
      surfaceEl.removeEventListener("pointerup", handlePointerUp);
      surfaceEl.removeEventListener("pointercancel", handlePointerUp);
    },
  };
}
